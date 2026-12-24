//! Drives the built binary. Tests using a stand-in compiler cover behaviour
//! that a healthy toolchain cannot show; tests marked `ignore` need the real
//! pruv and Z3 (`cargo test -- --include-ignored`, see README).
#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, Instant},
};

use serde_json::Value;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios/fixtures");

struct Lab {
    dir: tempfile::TempDir,
    pruv: Option<PathBuf>,
    z3: Option<PathBuf>,
}

impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("ws")).unwrap();
        let lab = Self { dir, pruv: None, z3: None };
        for name in ["spending_cap.pruv", "false_property.pruv", "syntax_error.pruv", "params.json"]
        {
            fs::copy(Path::new(FIXTURES).join(name), lab.ws().join(name)).unwrap();
        }
        lab
    }

    fn ws(&self) -> PathBuf {
        self.dir.path().join("ws")
    }

    fn script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// A compiler that reports `version` and `abi`, and runs `extra` for
    /// anything other than the probe.
    fn compiler(mut self, version: &str, abi: &str, extra: &str) -> Self {
        self.pruv = Some(self.script(
            "pruv",
            &format!(
                "[ \"$1\" = --version ] && echo 'pruv {version}' && exit 0\n\
                 [ \"$2\" = probe.pruv ] && echo 'Probe: ABI {abi}, 0/16 instructions, 0/2 state registers, 0 postconditions' && exit 0\n{extra}"
            ),
        ));
        self
    }

    /// The real tools, from PRUVSTUDIO_PRUV / PRUVSTUDIO_Z3 or PATH.
    fn real(mut self) -> Self {
        let find = |variable: &str, name: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .or_else(|| pruvstudio::process::find(name))
                .unwrap_or_else(|| panic!("this test needs {name}; set {variable}"))
        };
        self.pruv = Some(find("PRUVSTUDIO_PRUV", "pruv"));
        self.z3 = Some(find("PRUVSTUDIO_Z3", "z3"));
        self
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pruvstudio"));
        let absent = self.dir.path().join("absent");
        command
            .env_remove("PRUVSTUDIO_PARANO1D_SRC")
            .env_remove("NOID_PRUV_SOURCE_FIXTURE")
            .env_remove("NOID_PRUV_CLI_SOURCE")
            .arg("--workspace")
            .arg(self.ws())
            .arg("--pruv")
            .arg(self.pruv.as_ref().unwrap_or(&absent))
            .arg("--z3")
            .arg(self.z3.as_ref().unwrap_or(&absent))
            .args(arguments);
        command
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    /// Run, check the report against the published schema, and return it.
    fn report(&self, arguments: &[&str], exit: i32) -> (Value, PathBuf) {
        let output = self.run(arguments);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(exit), "{errors}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        let path = stdout
            .lines()
            .find_map(|line| line.strip_prefix("JSON report: "))
            .expect("report path");
        let report: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        let schema: Value =
            serde_json::from_str(include_str!("../docs/report.schema.json")).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        let problems: Vec<String> =
            validator.iter_errors(&report).map(|e| format!("{}: {e}", e.instance_path)).collect();
        assert!(problems.is_empty(), "{problems:#?}");
        let directory = Path::new(path).parent().unwrap().to_owned();
        assert!(!directory.join("tmp").exists(), "scratch files are removed");
        (report, directory)
    }
}

fn status<'a>(report: &'a Value, step: &str) -> &'a str {
    let steps = report["steps"].as_array().unwrap();
    steps.iter().find(|item| item["step_id"] == step).unwrap_or_else(|| panic!("no step {step}"))
        ["status"]
        .as_str()
        .unwrap()
}

fn code<'a>(report: &'a Value, step: &str) -> &'a Value {
    let steps = report["steps"].as_array().unwrap();
    &steps.iter().find(|item| item["step_id"] == step).unwrap()["diagnostic_code"]
}

const RUN: [&str; 4] = ["run", "spending_cap.pruv", "--params", "params.json"];

#[test]
fn missing_tools_block_and_still_leave_a_report() {
    let lab = Lab::new();
    let (report, directory) = lab.report(&RUN, 3);
    assert_eq!(report["status"], "Blocked");
    assert_eq!(*code(&report, "check"), "TOOL_NOT_FOUND");
    assert!(directory.join("report.html").is_file());
}

#[test]
fn doctor_reports_readiness_without_touching_the_workspace() {
    let lab = Lab::new();
    let output = lab.run(&["doctor", "--json"]);
    assert_eq!(output.status.code(), Some(3));
    let probes: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(probes[0]["status"], "Missing");
    assert!(probes[0]["remedy"].is_string());
    let names: Vec<&str> =
        probes.as_array().unwrap().iter().map(|probe| probe["name"].as_str().unwrap()).collect();
    // FR-002: the tools, the node binary and the fixtures.
    for name in [
        "cargo",
        "pruv",
        "z3",
        "parano1d-cli",
        "isolated-node",
        "python3",
        "unshare",
        "ip",
        "fuser",
        "taskset",
        "git",
        "NOID_PRUV_SOURCE_FIXTURE",
        "NOID_PRUV_CLI_SOURCE",
    ] {
        assert!(names.contains(&name), "doctor does not report {name}");
    }
    assert!(!lab.ws().join(".pruvstudio").exists());
}

#[test]
fn unqualified_versions_need_an_explicit_choice_and_other_abis_never_run() {
    let accept = "echo 'X: ABI 3, 1/16 instructions, 0/2 state registers, 0 postconditions'";
    let newer = Lab::new().compiler("0.2.0", "3", accept);
    let (report, _) = newer.report(&["check", "spending_cap.pruv"], 3);
    assert_eq!(*code(&report, "check"), "TOOL_VERSION_UNSUPPORTED");
    let (report, _) = newer.report(&["--allow-unqualified", "check", "spending_cap.pruv"], 0);
    assert_eq!(report["toolchain"][0]["status"], "Version mismatch");

    let other = Lab::new().compiler("0.1.0", "4", accept);
    let (report, _) = other.report(&["--allow-unqualified", "check", "spending_cap.pruv"], 3);
    assert_eq!(report["toolchain"][0]["status"], "Unsupported");
}

#[test]
fn unrecognised_success_is_not_a_pass() {
    let lab = Lab::new().compiler("0.1.0", "3", "echo all good");
    let (report, _) = lab.report(&["check", "spending_cap.pruv"], 1);
    assert_eq!(status(&report, "check"), "Failed");
}

#[test]
fn timeouts_stop_the_compiler_and_its_children() {
    let lab =
        Lab::new().compiler("0.1.0", "3", "sleep 30 & echo $! > \"$(dirname \"$0\")/child\"; wait");
    let started = Instant::now();
    let (report, _) = lab.report(&["--timeout", "1", "check", "spending_cap.pruv"], 1);
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_eq!(status(&report, "check"), "Failed");
    let child = fs::read_to_string(lab.dir.path().join("child")).unwrap();
    assert!(gone(child.trim()), "child {child} survived");
}

fn gone(pid: &str) -> bool {
    for _ in 0..50 {
        let state = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let alive = if cfg!(target_os = "linux") {
            !state.is_empty() && !state.contains(") Z ")
        } else {
            Command::new("kill").args(["-0", pid]).output().unwrap().status.success()
        };
        if !alive {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn interrupting_still_writes_a_report() {
    let lab = Lab::new().compiler("0.1.0", "3", "touch \"$(dirname \"$0\")/started\"; sleep 30");
    let child = lab
        .command(&["check", "spending_cap.pruv"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let waited = Instant::now();
    while !lab.dir.path().join("started").exists() {
        assert!(waited.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }
    Command::new("kill").args(["-INT", &child.id().to_string()]).status().unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    let path = stdout.lines().find_map(|line| line.strip_prefix("JSON report: ")).unwrap();
    let report: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(*code(&report, "check"), "CANCELLED");
}

#[test]
fn inputs_outside_the_workspace_and_bad_json_never_reach_the_compiler() {
    let lab = Lab::new().compiler("0.1.0", "3", "touch \"$(dirname \"$0\")/called\"; exit 1");
    fs::write(lab.dir.path().join("outside.pruv"), "x").unwrap();
    std::os::unix::fs::symlink(lab.dir.path().join("outside.pruv"), lab.ws().join("link.pruv"))
        .unwrap();
    fs::write(lab.ws().join("bad.json"), "{").unwrap();
    for arguments in [
        vec!["check", "../outside.pruv"],
        vec!["check", "link.pruv"],
        vec!["check", "params.json"],
        vec!["check", "spending_cap.pruv", "--params", "bad.json"],
    ] {
        let (report, _) = lab.report(&arguments, 1);
        assert_eq!(status(&report, "inputs"), "Failed", "{arguments:?}");
        assert_eq!(status(&report, "check"), "Blocked");
    }
    assert!(!lab.dir.path().join("called").exists());
}

#[test]
fn secrets_and_markup_do_not_reach_the_reports() {
    let secret = "correct-horse-battery-staple";
    let lab = Lab::new().compiler(
        "0.1.0",
        "3",
        &format!(
            "echo \"pruv: bad value {secret} <script>alert(1)</script> Bearer tok123\" >&2; exit 1"
        ),
    );
    fs::write(lab.ws().join("p.json"), format!("{{\"owner\": \"{secret}\"}}")).unwrap();
    let (_, directory) = lab.report(&["check", "spending_cap.pruv", "--params", "p.json"], 1);
    let mut seen = 0;
    for folder in [directory.clone(), directory.join("logs"), directory.join("artifacts")] {
        for entry in fs::read_dir(folder).unwrap().flatten().filter(|entry| entry.path().is_file())
        {
            let text = fs::read_to_string(entry.path()).unwrap();
            assert!(!text.contains(secret) && !text.contains("tok123"), "{:?}", entry.path());
            assert!(!text.contains(lab.ws().to_str().unwrap()), "{:?}", entry.path());
            seen += 1;
        }
    }
    assert!(seen >= 6);
    let html = fs::read_to_string(directory.join("report.html")).unwrap();
    assert!(!html.contains("<script") && html.contains("&lt;script&gt;"));
    assert!(!html.contains("http-equiv=\"refresh\"") && !html.contains("src="));
}

#[test]
fn an_input_changed_during_the_run_fails_it() {
    let lab = Lab::new().compiler(
        "0.1.0",
        "3",
        "echo ' ' >> \"$2\"; echo 'X: ABI 3, 1/16 instructions, 0/2 state registers, 0 postconditions'",
    );
    let (report, _) = lab.report(&["check", "spending_cap.pruv"], 1);
    assert_eq!(status(&report, "check"), "Passed");
    assert_eq!(*code(&report, "inputs-unchanged"), "INPUT_CHANGED");
}

#[test]
fn live_scenarios_are_blocked_never_green() {
    let (report, _) = Lab::new().report(&["scenario", "run", "--suite", "live"], 3);
    assert_eq!(report["status"], "Blocked");
    // Each script is told about its own fixture, not the other one's.
    let said = |index: usize| report["steps"][index]["summary"].as_str().unwrap();
    assert!(said(0).contains("NOID_PRUV_SOURCE_FIXTURE") && !said(0).contains("CLI_SOURCE"));
    assert!(said(1).contains("NOID_PRUV_CLI_SOURCE") && !said(1).contains("SOURCE_FIXTURE"));
}

#[test]
fn wrong_usage_exits_2_without_a_run() {
    let lab = Lab::new();
    for arguments in [
        vec!["scenario", "run", "no-such-scenario"],
        vec!["scenario", "run", "--suite", "typo"],
        vec!["export", "../ws", "--to", "x"],
        vec!["frobnicate"],
    ] {
        assert_eq!(lab.run(&arguments).status.code(), Some(2), "{arguments:?}");
    }
    assert!(!lab.ws().join(".pruvstudio").exists());
}

#[test]
fn export_copies_everything_and_never_overwrites() {
    let lab = Lab::new();
    let (report, directory) = lab.report(&RUN, 3);
    let id = report["run_id"].as_str().unwrap();
    let target = lab.dir.path().join("out");
    let arguments = ["export", id, "--to", target.to_str().unwrap()];
    assert_eq!(lab.run(&arguments).status.code(), Some(0));
    for artifact in report["artifacts"].as_array().unwrap() {
        assert!(target.join(artifact["path"].as_str().unwrap()).is_file());
    }
    assert_eq!(
        fs::read(directory.join("report.json")).unwrap(),
        fs::read(target.join("report.json")).unwrap()
    );
    assert_eq!(lab.run(&arguments).status.code(), Some(2));
    let listed = String::from_utf8(lab.run(&["runs"]).stdout).unwrap();
    assert!(listed.contains(id) && listed.contains("Blocked"));
}

#[test]
#[ignore = "needs the official pruv compiler and Z3"]
fn a_good_contract_passes_with_all_artifacts() {
    let lab = Lab::new().real();
    let (first, directory) = lab.report(&RUN, 0);
    assert_eq!(first["status"], "Passed");
    assert!(directory.join("artifacts/contract-definition.json").is_file());
    assert!(directory.join("artifacts/verification.smt2").is_file());
    // Everything but times, durations and the run ID is reproducible.
    let (second, _) = lab.report(&RUN, 0);
    let stable = |report: &Value| {
        let mut report = report.clone();
        for field in ["run_id", "started_at", "finished_at"] {
            report[field] = Value::Null;
        }
        for step in report["steps"].as_array_mut().unwrap() {
            step["started_at"] = Value::Null;
            step["duration_ms"] = Value::Null;
        }
        report
            .to_string()
            .replace(first["run_id"].as_str().unwrap(), "ID")
            .replace(second["run_id"].as_str().unwrap(), "ID")
    };
    assert_eq!(stable(&first), stable(&second));
}

#[test]
#[ignore = "needs the official pruv compiler and Z3"]
fn bad_contracts_fail_with_useful_reports() {
    let lab = Lab::new().real();
    let (report, _) = lab.report(&["run", "false_property.pruv", "--params", "params.json"], 1);
    assert_eq!(*code(&report, "verify"), "Z3_COUNTEREXAMPLE");
    let (report, _) = lab.report(&["run", "syntax_error.pruv", "--params", "params.json"], 1);
    assert_eq!(*code(&report, "check"), "COMPILER_REJECTED");
    assert_eq!(status(&report, "build"), "Blocked");
}

#[test]
#[ignore = "needs the official pruv compiler"]
fn no_solver_blocks_unless_verification_is_visibly_skipped() {
    let mut lab = Lab::new().real();
    lab.z3 = None;
    let (report, _) = lab.report(&RUN, 3);
    assert_eq!(*code(&report, "verify"), "Z3_NOT_FOUND");
    assert_eq!(status(&report, "build"), "Passed");
    let (report, _) = lab.report(&[&RUN[..], &["--skip-verify"]].concat(), 0);
    assert_eq!(status(&report, "verify"), "Skipped");
}

#[test]
#[ignore = "needs the official pruv compiler and Z3"]
fn a_contract_without_postconditions_is_not_verified() {
    let lab = Lab::new().real();
    fs::copy(Path::new(FIXTURES).join("probe.pruv"), lab.ws().join("probe.pruv")).unwrap();
    let (report, _) = lab.report(&["verify", "probe.pruv"], 1);
    assert_eq!(*code(&report, "verify"), "NO_POSTCONDITIONS");
}

#[test]
#[ignore = "needs the official pruv compiler and Z3"]
fn the_core_suite_and_workspace_scenarios_pass() {
    let lab = Lab::new().real();
    let (report, _) = lab.report(&["scenario", "run"], 0);
    assert_eq!(report["scenarios"].as_array().unwrap().len(), 14);

    fs::create_dir(lab.ws().join("fixtures")).unwrap();
    for name in ["spending_cap.pruv", "false_property.pruv", "params.json"] {
        fs::copy(Path::new(FIXTURES).join(name), lab.ws().join("fixtures").join(name)).unwrap();
    }
    let example = include_str!("../scenarios/example.json");
    fs::write(lab.ws().join("mine.json"), example).unwrap();
    lab.report(&["scenario", "run", "--file", "mine.json"], 0);
    // An unmet expectation fails the scenario and stops it.
    fs::write(lab.ws().join("wrong.json"), example.replace("spending_cap", "false_property"))
        .unwrap();
    let (report, _) = lab.report(&["scenario", "run", "--file", "wrong.json"], 1);
    assert_eq!(status(&report, "regression"), "Not Run");
}

/// A running `pruvstudio ui`, spoken to over plain HTTP.
struct Screen {
    child: std::process::Child,
    port: u16,
    token: String,
}

impl Screen {
    fn open(lab: &Lab) -> Self {
        use std::io::{BufRead, BufReader};
        let mut child = lab
            .command(&["ui", "--port", "0"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let mut link = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut link).unwrap();
        let (address, token) = link.trim().split_once("/#").unwrap();
        let port = address.strip_prefix("http://127.0.0.1:").unwrap().parse().unwrap();
        Self { child, port, token: token.into() }
    }

    fn send(&self, line: &str, host: &str, token: &str, body: &str) -> (u16, String) {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        write!(
            stream,
            "{line} HTTP/1.1\r\nHost: {host}\r\nX-Pruvstudio-Token: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        let (head, body) = reply.split_once("\r\n\r\n").unwrap();
        (head.split(' ').nth(1).unwrap().parse().unwrap(), body.into())
    }

    fn call(&self, line: &str, body: &str) -> (u16, String) {
        self.send(line, &format!("127.0.0.1:{}", self.port), &self.token, body)
    }

    fn finished(&self) -> Value {
        let deadline = Instant::now() + Duration::from_secs(30);
        while Instant::now() < deadline {
            let live: Value = serde_json::from_str(&self.call("GET /api/live", "").1).unwrap();
            if live["busy"] == false {
                return live;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the run did not finish");
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const ASK: &str = r#"{"source":"spending_cap.pruv","params":"params.json","skip_verify":false}"#;

#[test]
fn other_websites_and_unlisted_files_are_refused() {
    let lab = Lab::new();
    let screen = Screen::open(&lab);
    let host = format!("127.0.0.1:{}", screen.port);
    assert_eq!(screen.send("GET /", &host, "", "").0, 200);
    for line in ["GET /api/workspace", "GET /api/runs", "POST /api/run", "POST /api/cancel"] {
        assert_eq!(screen.send(line, &host, "wrong", ASK).0, 401, "{line}");
        assert_eq!(screen.send(line, "evil.example", &screen.token, ASK).0, 403, "{line}");
    }
    assert!(!lab.ws().join(".pruvstudio").exists());

    fs::write(lab.dir.path().join("outside.pruv"), "secret").unwrap();
    assert_eq!(screen.call("GET /api/source?path=../outside.pruv", "").0, 404);
    assert_eq!(screen.call("GET /api/source?path=params.json", "").0, 400);
    assert_eq!(screen.call("GET /api/source?path=spending_cap.pruv", "").0, 200);

    // No tools: the page must say Blocked, exactly like the command line.
    assert_eq!(screen.call("POST /api/run", ASK).0, 200);
    let live = screen.finished();
    assert_eq!(live["status"], "Blocked");
    let id = live["run_id"].as_str().unwrap();
    assert_eq!(screen.call(&format!("GET /api/runs/{id}"), "").0, 200);
    assert_eq!(screen.call(&format!("GET /api/file/{id}?path=report.html"), "").0, 200);
    for path in ["..%2F..%2F..%2Fparams.json", "%2Fetc%2Fpasswd", "missing"] {
        assert_eq!(screen.call(&format!("GET /api/file/{id}?path={path}"), "").0, 404, "{path}");
    }
    assert_eq!(screen.call("GET /api/runs/..", "").0, 404);
}

#[test]
fn stop_ends_the_run_but_not_the_screen() {
    let lab = Lab::new().compiler("0.1.0", "3", "sleep 60");
    let screen = Screen::open(&lab);
    assert_eq!(screen.call("POST /api/run", ASK).0, 200);
    assert_eq!(screen.call("POST /api/run", ASK).0, 409);
    std::thread::sleep(Duration::from_millis(500));
    let started = Instant::now();
    screen.call("POST /api/cancel", "{}");
    let live = screen.finished();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_ne!(live["status"], "Passed");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(screen.call("GET /api/runs", "").0, 200);
}

#[test]
#[ignore = "needs the official pruv compiler and Z3"]
fn the_screen_runs_a_real_contract() {
    let lab = Lab::new().real();
    let screen = Screen::open(&lab);
    screen.call("POST /api/run", ASK);
    let live = screen.finished();
    assert_eq!(live["status"], "Passed", "{live}");
    screen.call("POST /api/run", &ASK.replace("spending_cap", "false_property"));
    assert_eq!(screen.finished()["status"], "Failed");
}
