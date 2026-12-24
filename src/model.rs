//! The one status vocabulary and the versioned report model.

use serde::{Deserialize, Serialize};

pub const REPORT_SCHEMA: &str = "1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Passed,
    Failed,
    Blocked,
    Skipped,
    #[serde(rename = "Not Run")]
    NotRun,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Passed => "Passed",
            Status::Failed => "Failed",
            Status::Blocked => "Blocked",
            Status::Skipped => "Skipped",
            Status::NotRun => "Not Run",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Status::Passed => "✓",
            Status::Failed => "✗",
            Status::Blocked => "■",
            Status::Skipped => "↷",
            Status::NotRun => "·",
        }
    }

    /// Process exit code for a run that ends in this status.
    pub fn exit_code(self) -> u8 {
        match self {
            Status::Passed => 0,
            Status::Failed => 1,
            _ => 3,
        }
    }

    /// Combine required results. Only all-passed is Passed; an empty set, or a
    /// required step that was skipped or never ran, is not.
    pub fn combine(statuses: impl IntoIterator<Item = Status>) -> Status {
        let mut result = None;
        for status in statuses {
            result = Some(match (result, status) {
                (Some(Status::Failed), _) | (_, Status::Failed) => Status::Failed,
                (Some(Status::Blocked), _) | (_, Status::Blocked) => Status::Blocked,
                (Some(Status::NotRun), _) | (_, Status::NotRun) => Status::NotRun,
                (Some(Status::Skipped), _) | (_, Status::Skipped) => Status::Skipped,
                _ => Status::Passed,
            });
        }
        result.unwrap_or(Status::NotRun)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Diagnostic {
    ToolNotFound,
    ToolVersionUnsupported,
    InvalidWorkspace,
    InvalidSource,
    InvalidParameters,
    CompilerRejected,
    /// The source declares no `ensures`, so there is nothing to verify.
    NoPostconditions,
    #[serde(rename = "Z3_NOT_FOUND")]
    Z3NotFound,
    #[serde(rename = "Z3_COUNTEREXAMPLE")]
    Z3Counterexample,
    #[serde(rename = "Z3_INFEASIBLE")]
    Z3Infeasible,
    #[serde(rename = "Z3_TIMEOUT")]
    Z3Timeout,
    /// Z3 answered, but not conclusively. Upstream does not say why.
    #[serde(rename = "Z3_INCONCLUSIVE")]
    Z3Inconclusive,
    #[serde(rename = "Z3_EXECUTION_ERROR")]
    Z3ExecutionError,
    RuntimeUnavailable,
    FixtureMissing,
    ScenarioTimeout,
    ProcessStartFailed,
    ArtifactWriteFailed,
    /// An input file changed while it was being checked.
    InputChanged,
    /// The tool behaved differently from the scenario's declared expectation.
    UnexpectedOutcome,
    /// An upstream test failed, or the named test did not run.
    UpstreamTestFailed,
    Cancelled,
    CleanupFailed,
    Unknown,
}

/// What kind of evidence a step provides. Never merged into one "verified".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layer {
    Static,
    Formal,
    UpstreamNative,
    Live,
}

impl Layer {
    pub fn title(self) -> &'static str {
        match self {
            Layer::Static => "Static check",
            Layer::Formal => "Z3 postcondition check",
            Layer::UpstreamNative => "Upstream native test",
            Layer::Live => "Live lifecycle scenario",
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            Layer::Static => "The official compiler accepted or rejected this source with these parameters. Nothing was executed on a node.",
            Layer::Formal => "The official verifier checked declared postconditions for one successful call from any incoming state. That alone does not bound every reachable state: the initial state, inductive preservation, spending policy and closing need separate arguments.",
            Layer::UpstreamNative => "One of Parano1d's own tests ran against its native rules, using Parano1d's fixture contracts. It says nothing about your contract.",
            Layer::Live => "Real isolated node processes ran a contract lifecycle.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolStatus {
    Ready,
    Missing,
    Unsupported,
    #[serde(rename = "Version mismatch")]
    VersionMismatch,
}

impl ToolStatus {
    pub fn label(self) -> &'static str {
        match self {
            ToolStatus::Ready => "Ready",
            ToolStatus::Missing => "Missing",
            ToolStatus::Unsupported => "Unsupported",
            ToolStatus::VersionMismatch => "Version mismatch",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolProbe {
    pub name: String,
    pub needed_for: String,
    pub required: bool,
    pub status: ToolStatus,
    pub path: Option<String>,
    pub version: Option<String>,
    pub sha256: Option<String>,
    pub detail: String,
    /// How to resolve a tool that is not ready.
    pub remedy: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InputFile {
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub kind: String,
    /// Relative to the run directory.
    pub path: String,
    pub media_type: String,
    pub sha256: String,
    pub bytes: u64,
    pub redacted: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    pub step_id: String,
    pub scenario_id: Option<String>,
    pub layer: Layer,
    pub required: bool,
    pub title: String,
    pub status: Status,
    pub started_at: Option<String>,
    pub duration_ms: u64,
    pub exit_code: Option<i32>,
    pub tool: Option<String>,
    pub tool_version: Option<String>,
    pub command: Vec<String>,
    pub stdout_artifact: Option<String>,
    pub stderr_artifact: Option<String>,
    /// What the tool reported, even when a scenario expected exactly that.
    pub diagnostic_code: Option<Diagnostic>,
    pub expected: Option<String>,
    pub summary: String,
    pub hint: Option<String>,
}

impl Step {
    pub fn new(id: &str, title: &str, layer: Layer) -> Self {
        Self {
            step_id: id.to_owned(),
            scenario_id: None,
            layer,
            required: true,
            title: title.to_owned(),
            status: Status::NotRun,
            started_at: None,
            duration_ms: 0,
            exit_code: None,
            tool: None,
            tool_version: None,
            command: Vec::new(),
            stdout_artifact: None,
            stderr_artifact: None,
            diagnostic_code: None,
            expected: None,
            summary: "Not started".into(),
            hint: None,
        }
    }

    pub fn finish(
        mut self,
        status: Status,
        code: Option<Diagnostic>,
        summary: impl Into<String>,
    ) -> Self {
        self.status = status;
        self.diagnostic_code = code;
        self.summary = summary.into();
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioResult {
    pub scenario_id: String,
    pub title: String,
    pub purpose: String,
    pub category: String,
    pub layer: Layer,
    pub required: bool,
    pub provenance: String,
    pub status: Status,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Environment {
    pub os: String,
    pub arch: String,
    pub pruvstudio_version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub schema_version: String,
    pub run_id: String,
    pub kind: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub status: Status,
    pub workspace: String,
    /// The command line as given. Tools chosen through environment variables
    /// are recorded in `toolchain` instead.
    pub reproduce: Vec<String>,
    pub environment: Environment,
    pub source: Option<InputFile>,
    pub parameters: Option<InputFile>,
    pub toolchain: Vec<ToolProbe>,
    pub scenarios: Vec<ScenarioResult>,
    pub steps: Vec<Step>,
    pub artifacts: Vec<Artifact>,
    pub cleanup: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_nonempty_set_of_passes_passes() {
        use Status::*;
        assert_eq!(Status::combine([]), NotRun);
        assert_eq!(Status::combine([Passed, Passed]), Passed);
        for other in [Failed, Blocked, Skipped, NotRun] {
            assert_eq!(Status::combine([Passed, other, Passed]), other);
            assert_ne!(other.exit_code(), 0);
        }
        assert_eq!(Status::combine([Blocked, Failed, Skipped]), Failed);
        assert_eq!(Status::combine([Skipped, NotRun, Blocked]), Blocked);
    }
}
