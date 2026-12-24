//! Coordinates one run: inputs, tools, steps, artifacts, reports, cleanup.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::{
    html,
    model::{
        Diagnostic, Environment, InputFile, Layer, Report, ScenarioResult, Status, Step,
        ToolStatus, REPORT_SCHEMA,
    },
    process::{self, End, Invocation, Output},
    pruv::{self, Command, Verdict},
    redact::Redactor,
    scenario::{Action, Expect, Outcome, Prerequisite, Scenario, SolverKind, FIXTURES},
    toolchain::{Selection, Tool, Toolchain},
    workspace::{describe, timestamp, RunDir, Workspace, STATE_DIR},
};

pub struct Runner {
    pub workspace: Workspace,
    pub run: RunDir,
    pub report: Report,
    tools: Toolchain,
    redactor: Redactor,
    timeout: Duration,
    progress: bool,
}

/// Where scenario inputs come from.
pub enum Inputs {
    Builtin,
    /// Directory holding a workspace scenario file.
    Directory(PathBuf),
}

struct PruvJob<'a> {
    command: Command,
    source: &'a Path,
    params: Option<&'a Path>,
    z3: Option<&'a Path>,
    /// Relative to the run directory.
    output: Option<String>,
    timeout: Duration,
}

impl Runner {
    pub fn start(
        workspace: Workspace,
        kind: &str,
        selection: &Selection,
        timeout: Duration,
        reproduce: Vec<String>,
        progress: bool,
    ) -> Result<Self, String> {
        let run = workspace.create_run()?;
        let mut redactor = Redactor::default();
        if let Some(home) = std::env::var_os("HOME") {
            redactor.path(&home.to_string_lossy(), "~");
        }
        redactor.path(&workspace.root.to_string_lossy(), "<workspace>");
        let started_at = timestamp();
        let tools = Toolchain::detect(selection, &run.path.join("tmp"));
        let report = Report {
            schema_version: REPORT_SCHEMA.into(),
            run_id: run.id.clone(),
            kind: kind.into(),
            started_at,
            finished_at: None,
            status: Status::NotRun,
            workspace: redactor.text(&workspace.root.display().to_string()),
            reproduce: reproduce.iter().map(|argument| redactor.text(argument)).collect(),
            environment: Environment {
                os: std::env::consts::OS.into(),
                arch: std::env::consts::ARCH.into(),
                pruvstudio_version: env!("CARGO_PKG_VERSION").into(),
            },
            source: None,
            parameters: None,
            toolchain: Vec::new(),
            scenarios: Vec::new(),
            steps: Vec::new(),
            artifacts: Vec::new(),
            cleanup: "Not Run".into(),
        };
        Ok(Self { workspace, run, report, tools, redactor, timeout, progress })
    }

    fn record(&mut self, mut step: Step) -> Status {
        step.summary = self.redactor.text(&step.summary);
        let status = step.status;
        if self.progress {
            eprintln!("  {} {:<8} {}", status.icon(), status.label(), step.title);
            if status != Status::Passed {
                eprintln!("             {}", step.summary);
                if let Some(hint) = &step.hint {
                    eprintln!("             Hint: {hint}");
                }
            }
        }
        self.report.steps.push(step);
        status
    }

    fn execute(
        &mut self,
        step: &mut Step,
        tool: (&str, &Tool),
        call: &Invocation,
    ) -> Result<Output, Verdict> {
        step.tool = Some(tool.0.into());
        step.tool_version = Some(tool.1.version.clone());
        step.started_at = Some(timestamp());
        step.command = std::iter::once(call.program.as_os_str())
            .chain(call.arguments.iter().map(|argument| argument.as_os_str()))
            .map(|part| self.redactor.text(&part.to_string_lossy()))
            .collect();
        let output = process::run(call).map_err(|error| {
            Verdict::Broken(
                Diagnostic::ProcessStartFailed,
                format!("could not start {}: {error}", tool.0),
            )
        })?;
        step.duration_ms = output.duration.as_millis() as u64;
        step.exit_code = output.code();
        let base = match &step.scenario_id {
            Some(scenario) => format!("{scenario}.{}", step.step_id),
            None => step.step_id.clone(),
        };
        for (name, text) in [("stdout", &output.stdout), ("stderr", &output.stderr)] {
            let id = format!("{base}.{name}");
            let safe = self.redactor.text(text);
            let artifact = self
                .run
                .save(
                    &id,
                    "log",
                    &format!("logs/{id}.log"),
                    "text/plain",
                    safe != *text,
                    safe.as_bytes(),
                )
                .map_err(|error| Verdict::Broken(Diagnostic::ArtifactWriteFailed, error))?;
            self.report.artifacts.push(artifact);
            if name == "stdout" {
                step.stdout_artifact = Some(id);
            } else {
                step.stderr_artifact = Some(id);
            }
        }
        Ok(output)
    }

    /// Run one official command and judge what it said.
    fn pruv(&mut self, step: &mut Step, job: PruvJob) -> Verdict {
        let Some(tool) = self.tools.pruv.clone() else {
            return Verdict::Broken(
                Diagnostic::ToolNotFound,
                "the official pruv compiler is not ready".into(),
            );
        };
        let out = job.output.as_ref().map(|relative| self.run.path.join(relative));
        let tmp = self.run.path.join("tmp");
        let call = Invocation {
            program: &tool.path,
            arguments: pruv::arguments(job.command, job.source, job.params, job.z3, out.as_deref()),
            directory: &tmp,
            timeout: job.timeout,
        };
        let output = match self.execute(step, ("pruv", &tool), &call) {
            Ok(output) => output,
            Err(verdict) => return verdict,
        };
        let verdict = pruv::judge(job.command, job.source, job.params, &output);
        match (&verdict, job.output) {
            (Verdict::Accepted(_), Some(relative)) => match self.keep(step, job.command, &relative)
            {
                Ok(summary) => Verdict::Accepted(summary),
                Err(error) => Verdict::Broken(Diagnostic::ArtifactWriteFailed, error),
            },
            _ => verdict,
        }
    }

    /// Validate a file the compiler wrote before anything else can use it.
    fn keep(&mut self, step: &Step, command: Command, relative: &str) -> Result<String, String> {
        let path = self.run.path.join(relative);
        let (kind, media_type) = if command == Command::Build {
            let text =
                fs::read_to_string(&path).map_err(|error| format!("read definition: {error}"))?;
            let json: Value = serde_json::from_str(&text)
                .map_err(|error| format!("definition is not JSON: {error}"))?;
            if json["kind"] != "custom_program" || !json["definition"]["program"].is_array() {
                return Err("definition does not have the documented custom_program shape".into());
            }
            ("contract-definition", "application/json")
        } else {
            ("smt-query", "text/plain")
        };
        let id = match &step.scenario_id {
            Some(scenario) => format!("{scenario}.{}.output", step.step_id),
            None => format!("{}.output", step.step_id),
        };
        let artifact = self.run.register(&id, kind, relative, media_type, false)?;
        let summary = format!("Wrote {relative} (sha256 {}…)", &artifact.sha256[..12]);
        self.report.artifacts.push(artifact);
        Ok(summary)
    }

    fn inputs(
        &mut self,
        source: &Path,
        params: Option<&Path>,
    ) -> Result<(PathBuf, Option<PathBuf>), Box<Step>> {
        let mut step = Step::new("inputs", "Source and parameter files", Layer::Static);
        step.started_at = Some(timestamp());
        let fail = |code, message: String| {
            Box::new(step.clone().finish(Status::Failed, Some(code), message))
        };
        let source_path =
            self.workspace.input(source).map_err(|error| fail(Diagnostic::InvalidSource, error))?;
        if source_path.extension().is_none_or(|extension| extension != "pruv") {
            return Err(fail(Diagnostic::InvalidSource, "the source must be a .pruv file".into()));
        }
        let info = describe(&source_path, self.workspace.relative(&source_path))
            .map_err(|error| fail(Diagnostic::InvalidSource, error))?;
        self.report.source = Some(info);
        let mut saved = Vec::new();
        let text = fs::read(&source_path)
            .map_err(|error| fail(Diagnostic::InvalidSource, error.to_string()))?;
        let params_path = match params {
            None => None,
            Some(params) => {
                let bad = |message| fail(Diagnostic::InvalidParameters, message);
                let path = self.workspace.input(params).map_err(bad)?;
                let info = describe(&path, self.workspace.relative(&path)).map_err(bad)?;
                let json = fs::read_to_string(&path).map_err(|error| bad(error.to_string()))?;
                let value: Value = serde_json::from_str(&json)
                    .map_err(|error| bad(format!("{}: {error}", info.path)))?;
                if !value.is_object() {
                    return Err(bad(format!("{} must hold one JSON object", info.path)));
                }
                // From here on, unexpected values are redacted everywhere.
                let safe = self.redactor.parameters(&value);
                let redacted = safe != value;
                let safe = serde_json::to_string_pretty(&safe).expect("JSON value") + "\n";
                saved.push(self.run.save(
                    "parameters",
                    "parameters-snapshot",
                    "artifacts/parameters.redacted.json",
                    "application/json",
                    redacted,
                    safe.as_bytes(),
                ));
                self.report.parameters = Some(info);
                Some(path)
            }
        };
        let raw = String::from_utf8_lossy(&text);
        let safe = self.redactor.text(&raw);
        saved.push(self.run.save(
            "source",
            "source-snapshot",
            "artifacts/source.snapshot.pruv",
            "text/plain",
            safe != raw,
            safe.as_bytes(),
        ));
        for artifact in saved {
            self.report
                .artifacts
                .push(artifact.map_err(|error| fail(Diagnostic::ArtifactWriteFailed, error))?);
        }
        self.record(step.finish(
            Status::Passed,
            None,
            "Readable, inside the workspace, and hashed",
        ));
        Ok((source_path, params_path))
    }

    /// The quick workflow for a developer's own contract.
    pub fn contract(
        &mut self,
        source: &Path,
        params: Option<&Path>,
        commands: &[Command],
        skip_verify: bool,
    ) {
        let (source, params) = match self.inputs(source, params) {
            Ok(paths) => paths,
            Err(step) => {
                self.record(*step);
                for command in commands {
                    self.record(blocked_by(*command, "the input files were not accepted"));
                }
                return;
            }
        };
        let mut compiled = true;
        for command in commands {
            let mut step = Step::new(command.name(), command.title(), command.layer());
            if *command == Command::Verify && skip_verify {
                step.required = false;
                self.record(step.finish(Status::Skipped, None, "Left out with --skip-verify"));
                continue;
            }
            // Exporting the query needs postconditions too.
            if *command == Command::Smt && skip_verify {
                step.required = false;
                self.record(step.finish(Status::Skipped, None, "Left out with --skip-verify"));
                continue;
            }
            if *command != Command::Check && !compiled {
                self.record(blocked_by(*command, "the compiler check did not pass"));
                continue;
            }
            if let Some(missing) = self.unready(if *command == Command::Verify {
                &[Prerequisite::Pruv, Prerequisite::Z3]
            } else {
                &[Prerequisite::Pruv]
            }) {
                compiled = compiled && *command != Command::Check;
                step.hint = missing.2;
                self.record(step.finish(Status::Blocked, Some(missing.0), missing.1));
                continue;
            }
            let z3 = self.tools.z3.as_ref().map(|tool| tool.path.clone());
            let verdict = self.pruv(
                &mut step,
                PruvJob {
                    command: *command,
                    source: &source,
                    params: params.as_deref(),
                    z3: z3.as_deref().filter(|_| *command == Command::Verify),
                    output: match command {
                        Command::Build => Some("artifacts/contract-definition.json".into()),
                        Command::Smt => Some("artifacts/verification.smt2".into()),
                        _ => None,
                    },
                    timeout: self.timeout,
                },
            );
            let (status, code, summary) = match verdict {
                Verdict::Accepted(line) => (Status::Passed, None, line),
                Verdict::Rejected(code, message) => {
                    step.hint = pruv::hint(code, &message).map(str::to_owned);
                    let status = if code == Diagnostic::Z3NotFound {
                        Status::Blocked
                    } else {
                        Status::Failed
                    };
                    (status, Some(code), message)
                }
                Verdict::Broken(code, message) => (Status::Failed, Some(code), message),
            };
            compiled = compiled && (*command != Command::Check || status == Status::Passed);
            self.record(step.finish(status, code, summary));
        }
        self.unchanged(&source, params.as_deref());
    }

    /// Results describe the hashed bytes only if the files still have them.
    fn unchanged(&mut self, source: &Path, params: Option<&Path>) {
        let same = |path: &Path, info: &Option<InputFile>| {
            info.as_ref().is_some_and(|info| {
                crate::workspace::sha256(path).is_ok_and(|hash| hash == info.sha256)
            })
        };
        let ok = same(source, &self.report.source)
            && params.is_none_or(|params| same(params, &self.report.parameters));
        let step = Step::new("inputs-unchanged", "Inputs unchanged during the run", Layer::Static);
        self.record(if ok {
            step.finish(Status::Passed, None, "Both hashes still match")
        } else {
            step.finish(
                Status::Failed,
                Some(Diagnostic::InputChanged),
                "An input file changed while it was being checked; run again",
            )
        });
    }

    fn unready(&self, needs: &[Prerequisite]) -> Option<(Diagnostic, String, Option<String>)> {
        for need in needs {
            let (name, ready) = match need {
                Prerequisite::Pruv => ("pruv", self.tools.pruv.is_some()),
                Prerequisite::Z3 => ("z3", self.tools.z3.is_some()),
                Prerequisite::Cargo => ("cargo", self.tools.cargo.is_some()),
                Prerequisite::Parano1dSrc => ("parano1d-src", self.tools.source.is_some()),
                // Reported in detail by the live step itself.
                Prerequisite::LiveFixture => continue,
            };
            if ready {
                continue;
            }
            let probe = self.tools.probes.iter().find(|probe| probe.name == name)?;
            let code = match (need, probe.status) {
                (Prerequisite::Z3, ToolStatus::Missing) => Diagnostic::Z3NotFound,
                (Prerequisite::Parano1dSrc, ToolStatus::Missing) => Diagnostic::FixtureMissing,
                (_, ToolStatus::Missing) => Diagnostic::ToolNotFound,
                _ => Diagnostic::ToolVersionUnsupported,
            };
            return Some((
                code,
                format!("{name} is not ready ({}): {}", probe.status.label(), probe.detail),
                probe.remedy.clone(),
            ));
        }
        None
    }

    pub fn scenario(&mut self, scenario: &Scenario, inputs: &Inputs) {
        if self.progress {
            eprintln!("{}", scenario.title);
        }
        let started = Instant::now();
        let budget = Duration::from_secs(scenario.timeout_secs);
        let mut halted: Option<&str> = None;
        let mut statuses = Vec::new();
        for definition in &scenario.steps {
            let mut step = Step::new(&definition.id, &definition.title, scenario.layer);
            if let Action::Pruv { command, .. } = &definition.action {
                step.layer = command.layer();
            }
            step.scenario_id = Some(scenario.id.clone());
            step.required = scenario.required;
            step.expected = Some(describe_expectation(&definition.expect));
            if let Some(reason) = halted {
                statuses.push(self.record(step.finish(Status::NotRun, None, reason)));
                continue;
            }
            let done = if process::cancelled().load(Ordering::Relaxed) {
                step.finish(Status::NotRun, Some(Diagnostic::Cancelled), "The run was cancelled")
            } else if let Some(missing) = self.unready(&scenario.prerequisites) {
                step.hint = missing.2;
                step.finish(Status::Blocked, Some(missing.0), missing.1)
            } else {
                let left = budget.saturating_sub(started.elapsed());
                self.scenario_step(step, &definition.action, &definition.expect, inputs, left)
            };
            let status = self.record(done);
            statuses.push(status);
            if status != Status::Passed {
                halted = Some("An earlier step in this scenario did not pass");
            }
        }
        self.report.scenarios.push(ScenarioResult {
            scenario_id: scenario.id.clone(),
            title: scenario.title.clone(),
            purpose: scenario.purpose.clone(),
            category: scenario.category.clone(),
            layer: scenario.layer,
            required: scenario.required,
            provenance: scenario.provenance.clone(),
            status: Status::combine(statuses),
        });
    }

    fn scenario_step(
        &mut self,
        mut step: Step,
        action: &Action,
        expect: &Expect,
        inputs: &Inputs,
        left: Duration,
    ) -> Step {
        match action {
            Action::Pruv { command, source, params, solver, output_exists } => {
                let files = self.fixture(inputs, source).and_then(|source| {
                    let params =
                        params.as_ref().map(|params| self.fixture(inputs, params)).transpose()?;
                    Ok((source, params, self.solver(*solver)?))
                });
                let (source, params, z3) = match files {
                    Ok(files) => files,
                    Err(error) => {
                        return step.finish(
                            Status::Blocked,
                            Some(Diagnostic::FixtureMissing),
                            error,
                        )
                    }
                };
                let scenario = step.scenario_id.clone().unwrap_or_default();
                let extension = match command {
                    Command::Build => Some("json"),
                    Command::Smt => Some("smt2"),
                    _ => None,
                };
                let output =
                    extension.map(|ext| format!("artifacts/{scenario}.{}.{ext}", step.step_id));
                let sentinel = b"existing file\n";
                if let (true, Some(output)) = (*output_exists, &output) {
                    if let Err(error) =
                        crate::workspace::write_new(&self.run.path.join(output), sentinel)
                    {
                        return step.finish(
                            Status::Blocked,
                            Some(Diagnostic::ArtifactWriteFailed),
                            error.to_string(),
                        );
                    }
                }
                let verdict = self.pruv(
                    &mut step,
                    PruvJob {
                        command: *command,
                        source: &source,
                        params: params.as_deref(),
                        z3: z3.as_deref().filter(|_| *command == Command::Verify),
                        output: output.clone(),
                        timeout: left.min(self.timeout),
                    },
                );
                if let Some(output) = output {
                    let path = self.run.path.join(&output);
                    if *output_exists && !fs::read(&path).is_ok_and(|bytes| bytes == sentinel) {
                        return step.finish(
                            Status::Failed,
                            Some(Diagnostic::UnexpectedOutcome),
                            "The existing output file was modified",
                        );
                    }
                    if !output_exists && matches!(verdict, Verdict::Rejected(..)) && path.exists() {
                        return step.finish(
                            Status::Failed,
                            Some(Diagnostic::UnexpectedOutcome),
                            "A rejected build left an output file behind",
                        );
                    }
                }
                compare(step, expect, verdict)
            }
            Action::UpstreamTest { package, target, test } => {
                self.upstream_test(step, package, target.as_deref(), test, left)
            }
            Action::LiveScript { script } => {
                let missing = self.live_gaps();
                step.hint =
                    Some("Requirements: https://docs.parano1d.org/developers/testing".into());
                let reason = if missing.is_empty() {
                    format!("{script} was not run: this release detects live prerequisites but does not start nodes or miners")
                } else {
                    format!("{script} was not run. Missing: {}. This release does not start nodes or miners in any case", missing.join("; "))
                };
                let code = if missing.is_empty() {
                    Diagnostic::RuntimeUnavailable
                } else {
                    Diagnostic::FixtureMissing
                };
                step.finish(Status::Blocked, Some(code), reason)
            }
        }
    }

    fn live_gaps(&mut self) -> Vec<String> {
        if !self.tools.probes.iter().any(|probe| probe.name == "unshare") {
            let scratch = self.run.path.join("tmp");
            self.tools.detect_live(&scratch);
        }
        let mut gaps: Vec<String> = self
            .tools
            .probes
            .iter()
            .filter(|probe| {
                ["parano1d-cli", "parano1d-miner", "python3", "unshare"]
                    .contains(&probe.name.as_str())
                    && probe.status != ToolStatus::Ready
            })
            .map(|probe| probe.name.clone())
            .collect();
        for (variable, what) in [
            ("NOID_PRUV_NODE", "an isolated_v2_node built with an isolated proof bank"),
            ("NOID_PRUV_SOURCE_FIXTURE", "a stopped, passed qualification fixture"),
        ] {
            if !std::env::var_os(variable).is_some_and(|path| Path::new(&path).exists()) {
                gaps.push(format!("{variable} ({what})"));
            }
        }
        gaps
    }

    fn fixture(&self, inputs: &Inputs, name: &str) -> Result<PathBuf, String> {
        match inputs {
            Inputs::Builtin => {
                let text = FIXTURES
                    .iter()
                    .find(|(fixture, _)| *fixture == name)
                    .map(|(_, text)| *text)
                    .ok_or_else(|| format!("no built-in fixture '{name}'"))?;
                let path = self.run.path.join("tmp").join(name);
                if !path.exists() {
                    crate::workspace::write_new(&path, text.as_bytes())
                        .map_err(|error| error.to_string())?;
                }
                Ok(path)
            }
            Inputs::Directory(directory) => {
                let path = self.workspace.input(&directory.join(name))?;
                describe(&path, name.into())?;
                Ok(path)
            }
        }
    }

    fn solver(&self, kind: SolverKind) -> Result<Option<PathBuf>, String> {
        let tmp = self.run.path.join("tmp");
        let (name, script) = match kind {
            SolverKind::Detected => {
                return Ok(self.tools.z3.as_ref().map(|tool| tool.path.clone()))
            }
            SolverKind::Missing => return Ok(Some(tmp.join("no-such-z3"))),
            SolverKind::Inconclusive => {
                ("z3-inconclusive", "#!/bin/sh\ncat >/dev/null\necho unknown\necho unknown\n")
            }
            SolverKind::Broken => (
                "z3-broken",
                "#!/bin/sh\ncat >/dev/null\necho 'solver stand-in failed' >&2\nexit 3\n",
            ),
        };
        if !cfg!(unix) {
            return Err("solver stand-ins need a Unix shell".into());
        }
        let path = tmp.join(name);
        if !path.exists() {
            crate::workspace::write_new(&path, script.as_bytes())
                .map_err(|error| error.to_string())?;
            #[cfg(unix)]
            fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o700))
                .map_err(|error| error.to_string())?;
        }
        Ok(Some(path))
    }

    fn upstream_test(
        &mut self,
        mut step: Step,
        package: &str,
        target: Option<&str>,
        test: &str,
        left: Duration,
    ) -> Step {
        let (Some(cargo), Some(source)) = (self.tools.cargo.clone(), self.tools.source.clone())
        else {
            return step.finish(
                Status::Blocked,
                Some(Diagnostic::FixtureMissing),
                "cargo or the Parano1d checkout is not ready",
            );
        };
        let cache = self.workspace.root.join(STATE_DIR).join("cache/upstream-target");
        let mut arguments: Vec<std::ffi::OsString> =
            ["test", "--release", "--locked", "--offline", "-p", package].map(Into::into).into();
        match target {
            Some(target) => arguments.extend(["--test".into(), target.into()]),
            None => arguments.push("--lib".into()),
        }
        arguments.extend(["--target-dir".into(), cache.into()]);
        arguments.extend(["--", "--exact", test].map(Into::into));
        let call =
            Invocation { program: &cargo.path, arguments, directory: &source.path, timeout: left };
        let output = match self.execute(&mut step, ("cargo", &cargo), &call) {
            Ok(output) => output,
            Err(Verdict::Broken(code, message)) => {
                return step.finish(Status::Failed, Some(code), message)
            }
            Err(_) => unreachable!("execute only reports broken processes"),
        };
        let (status, code, summary) = judge_upstream(test, &output);
        if status == Status::Blocked {
            step.hint = Some(
                "Run `cargo fetch --locked` in the Parano1d checkout once; tests run offline."
                    .into(),
            );
        }
        step.finish(status, code, summary)
    }

    /// Clean up, settle the status and write both reports.
    pub fn finish(mut self) -> Result<(Report, PathBuf), String> {
        self.report.cleanup = match self.run.cleanup() {
            Ok(()) => "Passed".into(),
            Err(error) => {
                let step = Step::new("cleanup", "Scratch cleanup", Layer::Static);
                self.record(step.finish(Status::Failed, Some(Diagnostic::CleanupFailed), error));
                "Failed".into()
            }
        };
        self.report.toolchain = self
            .tools
            .probes
            .iter()
            .cloned()
            .map(|mut probe| {
                probe.path = probe.path.map(|path| self.redactor.text(&path));
                probe.detail = self.redactor.text(&probe.detail);
                probe
            })
            .collect();
        // Required steps decide. If everything was optional, judge what ran, so
        // an all-blocked optional suite is never reported as passed.
        let required: Vec<Status> =
            self.report.steps.iter().filter(|step| step.required).map(|step| step.status).collect();
        self.report.status = if required.is_empty() {
            Status::combine(self.report.steps.iter().map(|step| step.status))
        } else {
            Status::combine(required)
        };
        self.report.finished_at = Some(timestamp());
        let json =
            serde_json::to_string_pretty(&self.report).map_err(|error| error.to_string())? + "\n";
        for (name, text) in [("report.html", html::render(&self.report)), ("report.json", json)] {
            crate::workspace::write_new(&self.run.path.join(name), text.as_bytes())
                .map_err(|error| format!("write {name}: {error}"))?;
        }
        Ok((self.report, self.run.path))
    }
}

fn blocked_by(command: Command, reason: &str) -> Step {
    Step::new(command.name(), command.title(), command.layer()).finish(
        Status::Blocked,
        None,
        format!("Not attempted because {reason}"),
    )
}

fn describe_expectation(expect: &Expect) -> String {
    match (expect.outcome, expect.diagnostic) {
        (Outcome::Rejected, Some(code)) => {
            let code = serde_json::to_value(code).expect("plain enum");
            let text = expect
                .message_contains
                .as_ref()
                .map(|text| format!(", mentioning \"{text}\""))
                .unwrap_or_default();
            format!("Rejected with {}{text}", code.as_str().unwrap_or("UNKNOWN"))
        }
        _ => "Accepted".into(),
    }
}

fn compare(step: Step, expect: &Expect, verdict: Verdict) -> Step {
    let mentions = |message: &str| {
        expect.message_contains.as_ref().is_none_or(|wanted| message.contains(wanted.as_str()))
    };
    match (expect.outcome, verdict) {
        (_, Verdict::Broken(code, message)) => step.finish(Status::Failed, Some(code), message),
        (Outcome::Accepted, Verdict::Accepted(line)) if mentions(&line) => {
            step.finish(Status::Passed, None, line)
        }
        (Outcome::Rejected, Verdict::Rejected(code, message))
            if expect.diagnostic == Some(code) && mentions(&message) =>
        {
            step.finish(Status::Passed, Some(code), format!("Rejected as expected: {message}"))
        }
        (_, Verdict::Rejected(code, message)) => step.finish(
            Status::Failed,
            Some(code),
            format!("Rejected, but not as expected: {message}"),
        ),
        (_, Verdict::Accepted(line)) => step.finish(
            Status::Failed,
            Some(Diagnostic::UnexpectedOutcome),
            format!("Accepted, which does not match the expectation: {line}"),
        ),
    }
}

/// Exit 0 is not enough: a renamed test makes cargo succeed with 0 tests run.
fn judge_upstream(test: &str, output: &Output) -> (Status, Option<Diagnostic>, String) {
    let said = |result: &str| {
        let line = format!("test {test} ... {result}");
        output.stdout.lines().any(|candidate| candidate.trim_end() == line)
    };
    match output.end {
        End::TimedOut => {
            return (
                Status::Failed,
                Some(Diagnostic::ScenarioTimeout),
                "the upstream test did not finish in time".into(),
            )
        }
        End::Cancelled => return (Status::Failed, Some(Diagnostic::Cancelled), "cancelled".into()),
        End::Exited(_) => {}
    }
    if output.success() && said("ok") {
        (Status::Passed, None, format!("test {test} ... ok"))
    } else if said("FAILED") {
        (Status::Failed, Some(Diagnostic::UpstreamTestFailed), format!("test {test} ... FAILED"))
    } else if !output.success() && output.stderr.contains("--offline") {
        (
            Status::Blocked,
            Some(Diagnostic::FixtureMissing),
            "dependencies of the Parano1d checkout are not downloaded".into(),
        )
    } else {
        (
            Status::Failed,
            Some(Diagnostic::UpstreamTestFailed),
            "the named upstream test did not run; see the logs".into(),
        )
    }
}

/// Pick scenarios by ID or suite. Unknown names are errors, never ignored.
pub fn select(
    catalog: Vec<Scenario>,
    ids: &[String],
    suite: Option<&str>,
) -> Result<Vec<Scenario>, String> {
    let known: BTreeSet<&str> = catalog.iter().map(|scenario| scenario.id.as_str()).collect();
    if let Some(unknown) = ids.iter().find(|id| !known.contains(id.as_str())) {
        return Err(format!("unknown scenario '{unknown}'; see `pruvstudio scenario list`"));
    }
    let chosen: Vec<Scenario> = catalog
        .into_iter()
        .filter(|scenario| {
            if ids.is_empty() {
                suite.is_none_or(|suite| suite == "all" || suite == scenario.suite)
            } else {
                ids.contains(&scenario.id)
            }
        })
        .collect();
    if chosen.is_empty() {
        return Err(format!("suite '{}' has no scenarios", suite.unwrap_or("")));
    }
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(code: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            end: End::Exited(Some(code)),
            stdout: stdout.into(),
            stderr: stderr.into(),
            duration: Duration::ZERO,
        }
    }

    #[test]
    fn an_upstream_test_must_really_have_run() {
        let judge = |out: &Output| judge_upstream("a::b", out).0;
        assert_eq!(judge(&output(0, "running 1 test\ntest a::b ... ok\n", "")), Status::Passed);
        assert_eq!(
            judge(&output(0, "running 0 tests\ntest result: ok. 0 passed\n", "")),
            Status::Failed
        );
        assert_eq!(judge(&output(0, "test a::b2 ... ok\n", "")), Status::Failed);
        assert_eq!(judge(&output(101, "test a::b ... FAILED\n", "")), Status::Failed);
        assert_eq!(judge(&output(101, "", "error: could not compile")), Status::Failed);
        assert_eq!(judge(&output(101, "", "try without the --offline flag")), Status::Blocked);
    }

    #[test]
    fn a_rejection_for_the_wrong_reason_fails() {
        let step = || Step::new("s", "s", Layer::Static);
        let expect = Expect {
            outcome: Outcome::Rejected,
            diagnostic: Some(Diagnostic::Z3Counterexample),
            message_contains: None,
        };
        let status = |verdict| compare(step(), &expect, verdict).status;
        assert_eq!(
            status(Verdict::Rejected(Diagnostic::Z3Counterexample, String::new())),
            Status::Passed
        );
        assert_eq!(
            status(Verdict::Rejected(Diagnostic::Z3NotFound, String::new())),
            Status::Failed
        );
        assert_eq!(
            status(Verdict::Broken(Diagnostic::Z3Counterexample, String::new())),
            Status::Failed
        );
        assert_eq!(status(Verdict::Accepted(String::new())), Status::Failed);
    }

    #[test]
    fn unknown_selections_are_errors() {
        let all = crate::scenario::Catalog::builtin().scenarios;
        assert!(select(all.clone(), &["nope".into()], None).is_err());
        assert!(select(all.clone(), &[], Some("nope")).is_err());
        assert_eq!(select(all.clone(), &[], Some("all")).unwrap().len(), all.len());
    }
}
