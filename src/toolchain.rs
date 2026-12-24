//! Finds and probes tools. Probes are version, help and throwaway-file checks:
//! no node is started, and no wallet, chain or fixture is touched.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{
    model::{ToolProbe, ToolStatus},
    process::{self, Invocation, Output},
    workspace::sha256,
};

/// The upstream release these adapters were checked against.
pub const QUALIFIED_PRUV: &str = "0.1.0";
pub const QUALIFIED_ABI: &str = "3";
pub const QUALIFIED_COMMIT: &str = "6a483f5d9510a7cceec9dbc9df73793f5eda38d2";

const PROBE_CONTRACT: &str = include_str!("../scenarios/fixtures/probe.pruv");

#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub pruv: Option<PathBuf>,
    pub z3: Option<PathBuf>,
    pub parano1d_src: Option<PathBuf>,
    pub allow_unqualified: bool,
}

#[derive(Clone, Debug)]
pub struct Tool {
    pub path: PathBuf,
    pub version: String,
}

#[derive(Clone, Debug, Default)]
pub struct Toolchain {
    pub pruv: Option<Tool>,
    pub z3: Option<Tool>,
    pub cargo: Option<Tool>,
    pub source: Option<Tool>,
    pub probes: Vec<ToolProbe>,
}

const PRUV_REMEDY: &str = "Build it from the official source: `git clone https://github.com/ignotusnemo/parano1d`, then `cargo build --release --locked -p noid_pruv`. Add target/release to PATH or pass --pruv. It is not part of the Parano1d release archives. Guide: https://docs.parano1d.org/contracts/pruv";
const Z3_REMEDY: &str = "Install Z3 from https://github.com/Z3Prover/z3/releases, your system package manager, or `pip install z3-solver`. Then put `z3` on PATH or pass --z3.";
const SOURCE_REMEDY: &str = "Clone https://github.com/ignotusnemo/parano1d, check out the qualified commit, run `cargo fetch --locked` in it once, then pass --parano1d-src.";

fn probe(program: &Path, arguments: &[&str], directory: &Path) -> Option<Output> {
    process::run(&Invocation {
        program,
        arguments: arguments.iter().map(OsString::from).collect(),
        directory,
        timeout: Duration::from_secs(15),
    })
    .ok()
}

fn entry(name: &str, needed_for: &str, required: bool) -> ToolProbe {
    ToolProbe {
        name: name.into(),
        needed_for: needed_for.into(),
        required,
        status: ToolStatus::Missing,
        path: None,
        version: None,
        sha256: None,
        detail: format!("{name} was not found"),
        remedy: None,
    }
}

fn locate(chosen: &Option<PathBuf>, name: &str) -> Option<PathBuf> {
    match chosen {
        Some(path) => path.canonicalize().ok().filter(|path| process::executable(path)),
        None => process::find(name),
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().chars().take(200).collect()
}

impl Toolchain {
    /// `scratch` is an existing private directory for throwaway probe files.
    pub fn detect(selection: &Selection, scratch: &Path) -> Self {
        let mut found = Self::default();
        found.detect_pruv(selection, scratch);
        found.detect_z3(selection, scratch);
        found.detect_cargo(scratch);
        found.detect_source(selection, scratch);
        found
    }

    fn detect_pruv(&mut self, selection: &Selection, scratch: &Path) {
        let mut item = entry("pruv", "Checking, verifying and building contracts", true);
        item.remedy = Some(PRUV_REMEDY.into());
        if let Some(path) = locate(&selection.pruv, "pruv") {
            item.path = Some(path.display().to_string());
            item.sha256 = sha256(&path).ok();
            let version = probe(&path, &["--version"], scratch)
                .filter(Output::success)
                .and_then(|out| first_line(&out.stdout).strip_prefix("pruv ").map(str::to_owned));
            let source = scratch.join("probe.pruv");
            let abi = fs::write(&source, PROBE_CONTRACT)
                .ok()
                .and_then(|_| probe(&path, &["check", "probe.pruv"], scratch))
                .filter(Output::success)
                .and_then(|out| abi_version(&out.stdout));
            let _ = fs::remove_file(&source);
            item.version = version.clone();
            match (version, abi) {
                (None, _) => {
                    item.status = ToolStatus::Unsupported;
                    item.detail =
                        "this program does not identify itself as the Pruv compiler".into();
                }
                (Some(version), Some(abi)) if abi == QUALIFIED_ABI => {
                    let qualified = version == QUALIFIED_PRUV;
                    item.status =
                        if qualified { ToolStatus::Ready } else { ToolStatus::VersionMismatch };
                    item.detail = if qualified {
                        format!("compiled a probe contract for ABI {abi}")
                    } else {
                        format!("version {version} has not been qualified; {QUALIFIED_PRUV} has. Use --allow-unqualified to try it")
                    };
                    if qualified || selection.allow_unqualified {
                        self.pruv = Some(Tool { path, version });
                    }
                }
                (Some(_), abi) => {
                    item.status = ToolStatus::Unsupported;
                    item.detail = match abi {
                        Some(abi) => {
                            format!("targets ABI {abi}; only ABI {QUALIFIED_ABI} is supported")
                        }
                        None => "failed to compile a minimal ABI 3 probe contract".into(),
                    };
                }
            }
        }
        self.push(item);
    }

    fn detect_z3(&mut self, selection: &Selection, scratch: &Path) {
        let mut item = entry("z3", "Postcondition verification", true);
        item.remedy = Some(Z3_REMEDY.into());
        if let Some(path) = locate(&selection.z3, "z3") {
            item.path = Some(path.display().to_string());
            item.sha256 = sha256(&path).ok();
            item.version =
                probe(&path, &["--version"], scratch).filter(Output::success).and_then(|out| {
                    let line = first_line(&out.stdout);
                    line.strip_prefix("Z3 version ")
                        .and_then(|rest| rest.split_whitespace().next())
                        .map(str::to_owned)
                });
            let query = scratch.join("probe.smt2");
            // The logic, option and two-answer shape the official verifier relies on.
            let answers = fs::write(
                &query,
                "(set-logic QF_BV)\n(set-option :timeout 10000)\n(declare-fun x () (_ BitVec 64))\n(assert (bvult x (_ bv1 64)))\n(check-sat)\n(assert (distinct x (_ bv0 64)))\n(check-sat)\n",
            )
            .ok()
            .and_then(|_| probe(&path, &["-smt2", "probe.smt2"], scratch));
            let _ = fs::remove_file(&query);
            let works = answers.is_some_and(|out| {
                out.success() && out.stdout.split_whitespace().eq(["sat", "unsat"])
            });
            match item.version.clone() {
                Some(version) if works => {
                    item.status = ToolStatus::Ready;
                    item.detail = "answered a bit-vector probe correctly".into();
                    self.z3 = Some(Tool { path, version });
                }
                _ => {
                    item.status = ToolStatus::Unsupported;
                    item.detail =
                        "did not identify itself as Z3 and answer a bit-vector probe".into();
                }
            }
        }
        self.push(item);
    }

    fn detect_cargo(&mut self, scratch: &Path) {
        let mut item = entry("cargo", "Upstream native tests; building pruv", false);
        item.remedy = Some("Install Rust with rustup: https://rustup.rs".into());
        if let Some(path) = process::find("cargo") {
            item.path = Some(path.display().to_string());
            let version = probe(&path, &["--version"], scratch)
                .filter(Output::success)
                .and_then(|out| first_line(&out.stdout).strip_prefix("cargo ").map(str::to_owned));
            item.version = version.clone();
            item.status =
                if version.is_some() { ToolStatus::Ready } else { ToolStatus::Unsupported };
            item.detail = "answered a version probe".into();
            if let Some(version) = version {
                self.cargo = Some(Tool { path, version });
            } else {
                item.detail = "did not answer a version probe".into();
            }
        }
        self.push(item);
    }

    fn detect_source(&mut self, selection: &Selection, scratch: &Path) {
        let mut item = entry("parano1d-src", "Upstream native tests", false);
        item.remedy = Some(SOURCE_REMEDY.into());
        item.detail = "no Parano1d source checkout was given".into();
        if let Some(chosen) = &selection.parano1d_src {
            item.path = Some(chosen.display().to_string());
            match chosen.canonicalize() {
                Ok(path) if path.join("noid_pruv/Cargo.toml").is_file() => {
                    let git = process::find("git");
                    let ask = |arguments: &[&str]| {
                        git.as_ref()
                            .and_then(|git| probe(git, arguments, &path))
                            .filter(Output::success)
                            .map(|out| out.stdout.trim().to_owned())
                    };
                    let commit = ask(&["rev-parse", "HEAD"]);
                    let clean = ask(&["status", "--porcelain", "--untracked-files=no"])
                        .is_some_and(|changes| changes.is_empty());
                    item.version = commit.clone();
                    let qualified = clean && commit.as_deref() == Some(QUALIFIED_COMMIT);
                    item.status =
                        if qualified { ToolStatus::Ready } else { ToolStatus::VersionMismatch };
                    item.detail = if qualified {
                        "unmodified checkout of the qualified commit".into()
                    } else {
                        format!("expected an unmodified checkout of {QUALIFIED_COMMIT}. Use --allow-unqualified to try this one")
                    };
                    if qualified || selection.allow_unqualified {
                        self.source = Some(Tool {
                            path,
                            version: commit.unwrap_or_else(|| "unknown".into()),
                        });
                    }
                }
                _ => {
                    item.status = ToolStatus::Unsupported;
                    item.detail = "not a Parano1d source checkout (noid_pruv is missing)".into();
                }
            }
        }
        let _ = scratch;
        self.push(item);
    }

    fn push(&mut self, mut item: ToolProbe) {
        if item.status == ToolStatus::Ready {
            item.remedy = None;
        }
        self.probes.push(item);
    }

    /// Optional tools that only the upstream live scenarios use.
    pub fn detect_live(&mut self, scratch: &Path) {
        for (name, flag, remedy) in [
            ("parano1d-cli", "--version", "Included in the Parano1d Core archive: https://git.parano1d.org/ignotusnemo/parano1d/releases"),
            ("parano1d-miner", "--version", "Included in the Parano1d Core archive: https://git.parano1d.org/ignotusnemo/parano1d/releases"),
            ("python3", "--version", "Install Python 3 from your system package manager"),
            ("unshare", "--version", "Part of util-linux; Linux only. Other systems have no equivalent the upstream scripts accept"),
        ] {
            let mut item = entry(name, "Upstream live scenarios", false);
            item.remedy = Some(remedy.into());
            if let Some(path) = process::find(name) {
                item.path = Some(path.display().to_string());
                match probe(&path, &[flag], scratch).filter(Output::success) {
                    Some(out) => {
                        item.status = ToolStatus::Ready;
                        item.version = Some(first_line(&out.stdout));
                        item.detail = "answered a version probe".into();
                    }
                    None => {
                        item.status = ToolStatus::Unsupported;
                        item.detail = "did not answer a version probe".into();
                    }
                }
            }
            self.push(item);
        }
    }
}

/// `Name: ABI 3, 3/16 instructions, …`
pub fn abi_version(stdout: &str) -> Option<String> {
    let rest = stdout.split_once(": ABI ")?.1;
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    (end > 0).then(|| rest[..end].to_owned())
}
