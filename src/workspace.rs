//! The selected directory, its inputs, and append-only run directories.

use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};

use crate::model::{Artifact, InputFile, Report};

pub const STATE_DIR: &str = ".pruvstudio";
/// The official compiler's own bound on source and parameter files.
pub const MAX_INPUT: u64 = 64 * 1024;

#[derive(Clone, Debug)]
pub struct Workspace {
    pub root: PathBuf,
}

impl Workspace {
    pub fn open(path: &Path) -> Result<Self, String> {
        let root = path
            .canonicalize()
            .map_err(|error| format!("workspace {}: {error}", path.display()))?;
        fs::read_dir(&root).map_err(|error| format!("workspace {}: {error}", root.display()))?;
        Ok(Self { root })
    }

    /// Resolve an existing regular file, refusing anything that ends up
    /// outside the workspace, whether through `..` or a symlink.
    pub fn input(&self, path: &Path) -> Result<PathBuf, String> {
        let full = self
            .root
            .join(path)
            .canonicalize()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        if !full.starts_with(&self.root) {
            return Err(format!(
                "{} is outside the workspace {}",
                path.display(),
                self.root.display()
            ));
        }
        if !full.is_file() {
            return Err(format!("{} is not a regular file", path.display()));
        }
        Ok(full)
    }

    pub fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).unwrap_or(path).display().to_string()
    }

    fn state(&self) -> Result<PathBuf, String> {
        let state = self.root.join(STATE_DIR);
        if state.symlink_metadata().is_ok_and(|meta| !meta.is_dir()) {
            return Err(format!("{} must be a real directory", state.display()));
        }
        Ok(state)
    }

    pub fn runs(&self) -> Result<PathBuf, String> {
        let runs = self.state()?.join("runs");
        if runs.symlink_metadata().is_ok_and(|meta| !meta.is_dir()) {
            return Err(format!("{} must be a real directory", runs.display()));
        }
        Ok(runs)
    }

    /// Look up a finished run by ID. IDs are single path components.
    pub fn run(&self, id: &str) -> Result<PathBuf, String> {
        let mut parts = Path::new(id).components();
        if !matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None)) {
            return Err(format!("'{id}' is not a run ID"));
        }
        let run = self.runs()?.join(id);
        if run.join("report.json").is_file() {
            Ok(run)
        } else {
            Err(format!("no completed run '{id}' in this workspace"))
        }
    }

    /// Every run, oldest first. A run without a readable report has none.
    pub fn history(&self) -> Result<Vec<(String, Option<Report>)>, String> {
        let mut ids: Vec<String> = match fs::read_dir(self.runs()?) {
            Ok(entries) => entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(format!("list runs: {error}")),
        };
        ids.sort();
        Ok(ids
            .into_iter()
            .map(|id| {
                let report = self.report(&id).ok();
                (id, report)
            })
            .collect())
    }

    pub fn report(&self, id: &str) -> Result<Report, String> {
        let text = fs::read_to_string(self.run(id)?.join("report.json"))
            .map_err(|error| format!("read report: {error}"))?;
        serde_json::from_str(&text).map_err(|error| format!("read report: {error}"))
    }

    /// Contract sources and JSON files in the workspace, by relative path.
    /// Hidden and build directories are left out, and symlinks not followed.
    pub fn files(&self) -> Vec<String> {
        const MAX_FILES: usize = 500;
        const MAX_DEPTH: usize = 6;
        let mut found = Vec::new();
        let mut queue = vec![(self.root.clone(), 0)];
        while let Some((directory, depth)) = queue.pop() {
            for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_dir() {
                    let skip = name.starts_with('.') || name == "target" || name == "node_modules";
                    if !skip && depth < MAX_DEPTH {
                        queue.push((entry.path(), depth + 1));
                    }
                } else if kind.is_file() && (name.ends_with(".pruv") || name.ends_with(".json")) {
                    found.push(self.relative(&entry.path()));
                    if found.len() == MAX_FILES {
                        return found;
                    }
                }
            }
        }
        found.sort();
        found
    }

    pub fn create_run(&self) -> Result<RunDir, String> {
        let fail = |error: std::io::Error| format!("create run directory: {error}");
        let runs = self.runs()?;
        fs::create_dir_all(&runs).map_err(fail)?;
        // Reports can hold contract terms; keep them out of version control.
        let ignore = self.root.join(STATE_DIR).join(".gitignore");
        if !ignore.exists() {
            let _ = write_new(&ignore, b"*\n");
        }
        for attempt in 0..1000u32 {
            let stamp = timestamp().replace(['-', ':'], "");
            let id = format!("{stamp}-{:04x}", (std::process::id() ^ (attempt << 8)) & 0xffff);
            let path = runs.join(&id);
            match fs::create_dir(&path) {
                Ok(()) => {
                    for part in ["logs", "artifacts", "tmp"] {
                        fs::create_dir(path.join(part)).map_err(fail)?;
                    }
                    return Ok(RunDir { id, path });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(fail(error)),
            }
        }
        Err("could not choose a unique run ID".into())
    }
}

#[derive(Clone, Debug)]
pub struct RunDir {
    pub id: String,
    pub path: PathBuf,
}

impl RunDir {
    pub fn save(
        &self,
        id: &str,
        kind: &str,
        relative: &str,
        media_type: &str,
        redacted: bool,
        bytes: &[u8],
    ) -> Result<Artifact, String> {
        write_new(&self.path.join(relative), bytes)
            .map_err(|error| format!("write {relative}: {error}"))?;
        self.register(id, kind, relative, media_type, redacted)
    }

    /// Record a file that an official tool wrote into the run directory.
    pub fn register(
        &self,
        id: &str,
        kind: &str,
        relative: &str,
        media_type: &str,
        redacted: bool,
    ) -> Result<Artifact, String> {
        let path = self.path.join(relative);
        let bytes = path.metadata().map_err(|error| format!("{relative}: {error}"))?.len();
        Ok(Artifact {
            id: id.into(),
            kind: kind.into(),
            path: relative.into(),
            media_type: media_type.into(),
            sha256: sha256(&path)?,
            bytes,
            redacted,
        })
    }

    /// Removes only this run's own scratch directory.
    pub fn cleanup(&self) -> Result<(), String> {
        fs::remove_dir_all(self.path.join("tmp")).map_err(|error| error.to_string())
    }
}

pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)
}

pub fn sha256(path: &Path) -> Result<String, String> {
    let fail = |error: std::io::Error| format!("hash {}: {error}", path.display());
    let mut file = File::open(path).map_err(fail)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut buffer).map_err(fail)? {
            0 => break,
            count => hasher.update(&buffer[..count]),
        }
    }
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn describe(path: &Path, display: String) -> Result<InputFile, String> {
    let bytes = path.metadata().map_err(|error| format!("{display}: {error}"))?.len();
    if bytes > MAX_INPUT {
        return Err(format!("{display} exceeds the compiler's 64 KiB limit"));
    }
    Ok(InputFile { sha256: sha256(path)?, path: display, bytes })
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn timestamp() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format_utc(seconds)
}

fn format_utc(seconds: u64) -> String {
    // Civil-from-days, with years starting in March.
    let days = seconds / 86_400 + 719_468;
    let era = days / 146_097;
    let day_of_era = days % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let time = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3_600,
        time / 60 % 60,
        time % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formatting() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_utc(1_798_761_600), "2027-01-01T00:00:00Z");
    }

    #[test]
    fn inputs_cannot_leave_the_workspace() {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("work");
        fs::create_dir(&root).unwrap();
        fs::write(outer.path().join("outside.pruv"), "x").unwrap();
        fs::write(root.join("inside.pruv"), "x").unwrap();
        let workspace = Workspace::open(&root).unwrap();
        assert!(workspace.input(Path::new("inside.pruv")).is_ok());
        assert!(workspace.input(Path::new("../outside.pruv")).is_err());
        assert!(workspace.input(&outer.path().join("outside.pruv")).is_err());
        assert!(workspace.input(Path::new(".")).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outer.path().join("outside.pruv"), root.join("link.pruv"))
                .unwrap();
            assert!(workspace.input(Path::new("link.pruv")).is_err());
            std::os::unix::fs::symlink(outer.path(), root.join(STATE_DIR)).unwrap();
            assert!(workspace.create_run().is_err());
        }
    }

    #[test]
    fn runs_are_unique_and_files_are_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(root.path()).unwrap();
        let (first, second) = (workspace.create_run().unwrap(), workspace.create_run().unwrap());
        assert_ne!(first.path, second.path);
        first.save("a", "log", "logs/a", "text/plain", false, b"one").unwrap();
        assert!(first.save("a", "log", "logs/a", "text/plain", false, b"two").is_err());
        assert_eq!(fs::read(first.path.join("logs/a")).unwrap(), b"one");
        for bad in ["../x", "a/b", "/etc", "", ".."] {
            assert!(workspace.run(bad).is_err(), "{bad}");
        }
    }
}
