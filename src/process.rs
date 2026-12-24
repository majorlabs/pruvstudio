//! Runs one external program: argument array, no shell, filtered environment,
//! bounded time and output, and no surviving children.

use std::{
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, OnceLock,
    },
    time::{Duration, Instant},
};

const OUTPUT_CAP: usize = 4 * 1024 * 1024;
/// Everything else, including tokens and proxies, is withheld from children.
const ENVIRONMENT: [&str; 10] = [
    "PATH",
    "HOME",
    "TMPDIR",
    "LANG",
    "LC_ALL",
    "CARGO_HOME",
    "RUSTUP_HOME",
    "SYSTEMROOT",
    "TEMP",
    "USERPROFILE",
];

pub fn cancelled() -> &'static Arc<AtomicBool> {
    static FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    FLAG.get_or_init(Default::default)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Exited(Option<i32>),
    TimedOut,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct Output {
    pub end: End,
    pub stdout: String,
    pub stderr: String,
    pub duration: Duration,
}

impl Output {
    pub fn success(&self) -> bool {
        self.end == End::Exited(Some(0))
    }
    pub fn code(&self) -> Option<i32> {
        match self.end {
            End::Exited(code) => code,
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Invocation<'a> {
    pub program: &'a Path,
    pub arguments: Vec<OsString>,
    pub directory: &'a Path,
    pub timeout: Duration,
}

fn drain(mut stream: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buffer = [0u8; 16 * 1024];
        let mut dropped = 0usize;
        // Keep reading past the cap so a noisy child never blocks on its pipe.
        while let Ok(count) = stream.read(&mut buffer) {
            if count == 0 {
                break;
            }
            let room = OUTPUT_CAP.saturating_sub(kept.len()).min(count);
            kept.extend_from_slice(&buffer[..room]);
            dropped += count - room;
        }
        let mut text = String::from_utf8_lossy(&kept).into_owned();
        if dropped > 0 {
            text.push_str(&format!("\n[pruvstudio: {dropped} further bytes not kept]\n"));
        }
        let _ = sender.send(text);
    });
    receiver
}

pub fn run(call: &Invocation) -> std::io::Result<Output> {
    let mut command = Command::new(call.program);
    command
        .args(&call.arguments)
        .current_dir(call.directory)
        .env_clear()
        .envs(ENVIRONMENT.iter().filter_map(|name| Some((name, std::env::var_os(name)?))))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let started = Instant::now();
    let mut child = command.spawn()?;
    let stdout = drain(child.stdout.take().expect("piped"));
    let stderr = drain(child.stderr.take().expect("piped"));
    let end = loop {
        if let Some(status) = child.try_wait()? {
            break End::Exited(status.code());
        }
        let reason = if cancelled().load(Ordering::Relaxed) {
            End::Cancelled
        } else if started.elapsed() >= call.timeout {
            End::TimedOut
        } else {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        kill_group(child.id());
        let _ = child.kill();
        let _ = child.wait();
        break reason;
    };
    let duration = started.elapsed();
    // Anything the program left running in its group goes too.
    kill_group(child.id());
    let grace = Duration::from_secs(5);
    let missing = |_| "[pruvstudio: output stream was still held open]\n".to_owned();
    Ok(Output {
        end,
        stdout: stdout.recv_timeout(grace).unwrap_or_else(missing),
        stderr: stderr.recv_timeout(grace).unwrap_or_else(missing),
        duration,
    })
}

#[cfg(unix)]
fn kill_group(leader: u32) {
    if let Ok(group) = i32::try_from(leader) {
        // SAFETY: kill(2) takes no pointers. The group was created for this
        // child, and its ID stays reserved while any member is alive.
        unsafe { libc::kill(-group, libc::SIGKILL) };
    }
}

#[cfg(not(unix))]
fn kill_group(_leader: u32) {}

/// Find a program by name on absolute PATH entries only, so a file planted in
/// the workspace cannot be picked up through an empty or relative entry.
pub fn find(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(&file))
        .find(|path| executable(path))
}

pub fn executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    let runnable = std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runnable = true;
    metadata.is_file() && runnable
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn shell(script: &str, timeout: Duration) -> Output {
        run(&Invocation {
            program: Path::new("/bin/sh"),
            arguments: vec!["-c".into(), script.into()],
            directory: Path::new("/"),
            timeout,
        })
        .unwrap()
    }

    #[test]
    fn streams_and_exit_codes_are_separate() {
        let output = shell("echo out; echo err >&2; exit 7", Duration::from_secs(5));
        assert_eq!((output.stdout.as_str(), output.stderr.as_str()), ("out\n", "err\n"));
        assert_eq!(output.code(), Some(7));
    }

    #[test]
    fn timeout_kills_grandchildren_too() {
        let started = Instant::now();
        let output = shell("sleep 60 & echo $!; wait", Duration::from_millis(300));
        assert_eq!(output.end, End::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(5));
        let pid: i32 = output.stdout.trim().parse().unwrap();
        // The orphan may stay a zombie until init reaps it; it must not run.
        std::thread::sleep(Duration::from_millis(100));
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        assert!(state.is_empty() || state.contains(") Z "), "still running: {state}");
    }

    #[test]
    fn only_allowlisted_environment_is_passed() {
        // Cargo sets this for every test process.
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        let output = shell("env", Duration::from_secs(5));
        assert!(output.stdout.contains("PATH="));
        assert!(!output.stdout.contains("CARGO_MANIFEST_DIR"));
    }

    #[test]
    fn output_is_bounded() {
        let output = shell("head -c 6000000 /dev/zero | tr '\\0' x", Duration::from_secs(20));
        assert!(output.success());
        assert!(output.stdout.len() < OUTPUT_CAP + 200);
        assert!(output.stdout.contains("further bytes not kept"));
    }
}
