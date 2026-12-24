//! Adapter for the official `pruv` 0.1.0 command line.
//!
//! That release has no machine-readable diagnostics: it prints one
//! `pruv: …` line and exits 1. Classification therefore relies on message
//! prefixes recorded from the real binary (see docs/research.md). Anything
//! unfamiliar stays UNKNOWN, and success always needs exit status 0.

use std::{ffi::OsString, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    model::{Diagnostic, Layer},
    process::{End, Output},
    toolchain::{abi_version, QUALIFIED_ABI},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Check,
    Verify,
    Build,
    Smt,
}

impl Command {
    pub fn name(self) -> &'static str {
        match self {
            Command::Check => "check",
            Command::Verify => "verify",
            Command::Build => "build",
            Command::Smt => "smt",
        }
    }
    pub fn layer(self) -> Layer {
        if self == Command::Verify {
            Layer::Formal
        } else {
            Layer::Static
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Command::Check => "Compiler check",
            Command::Verify => "Postcondition verification",
            Command::Build => "Contract definition build",
            Command::Smt => "SMT-LIB export",
        }
    }
}

pub fn arguments(
    command: Command,
    source: &Path,
    params: Option<&Path>,
    z3: Option<&Path>,
    out: Option<&Path>,
) -> Vec<OsString> {
    let mut list: Vec<OsString> = vec![command.name().into(), source.into()];
    for (flag, value) in [("--params", params), ("--z3", z3), ("--out", out)] {
        if let Some(value) = value {
            list.push(flag.into());
            list.push(value.into());
        }
    }
    list
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Accepted(String),
    /// The official tool ran and refused.
    Rejected(Diagnostic, String),
    /// The tool did not get to answer. Never satisfies any expectation.
    Broken(Diagnostic, String),
}

pub fn judge(command: Command, source: &Path, params: Option<&Path>, output: &Output) -> Verdict {
    match output.end {
        End::TimedOut => {
            return Verdict::Broken(
                Diagnostic::ScenarioTimeout,
                "pruv did not finish in time and was stopped".into(),
            )
        }
        End::Cancelled => return Verdict::Broken(Diagnostic::Cancelled, "cancelled".into()),
        End::Exited(_) => {}
    }
    let line = output.stdout.lines().next().unwrap_or("").to_owned();
    if output.success() {
        // Exit 0 is necessary; for the two commands with a documented result
        // line, that line must also say what we are about to report.
        let recognised = match command {
            Command::Check => abi_version(&line).as_deref() == Some(QUALIFIED_ABI),
            Command::Verify => line
                .ends_with(" postconditions verified for every successful ABI 3 integer execution"),
            Command::Build | Command::Smt => true,
        };
        return if recognised {
            Verdict::Accepted(line)
        } else {
            Verdict::Broken(Diagnostic::Unknown, "pruv exited 0 with unrecognised output".into())
        };
    }
    if output.code() != Some(1) {
        return Verdict::Broken(
            Diagnostic::Unknown,
            format!("pruv ended abnormally (exit {:?})", output.code()),
        );
    }
    let Some(message) = output.stderr.trim().strip_prefix("pruv: ") else {
        return Verdict::Broken(
            Diagnostic::Unknown,
            "pruv failed without a recognised message".into(),
        );
    };
    Verdict::Rejected(classify(source, params, message), message.to_owned())
}

fn classify(source: &Path, params: Option<&Path>, message: &str) -> Diagnostic {
    // Prefixes only: contract text can appear later in a message.
    let starts = |prefix: &str| message.starts_with(prefix);
    if let Some(rest) = message.strip_prefix(&format!("{}:", source.display())) {
        // Drop an optional `line:column: ` position.
        let detail = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == ':').trim_start();
        let about_parameters = [
            "missing parameter '",
            "unknown parameter '",
            "u64 parameters require",
            "parameter exceeds u64",
            "parameters must be a JSON object",
        ];
        return if about_parameters.iter().any(|prefix| detail.starts_with(prefix)) {
            Diagnostic::InvalidParameters
        } else {
            Diagnostic::CompilerRejected
        };
    }
    if params.is_some_and(|params| starts(&format!("{}:", params.display()))) {
        Diagnostic::InvalidParameters
    } else if starts("postcondition violated by a successful") {
        Diagnostic::Z3Counterexample
    } else if starts("integer program has no successful execution") {
        Diagnostic::Z3Infeasible
    } else if starts("declare at least one ensures") {
        Diagnostic::NoPostconditions
    } else if starts("start Z3: No such file") {
        Diagnostic::Z3NotFound
    } else if starts("Z3 exceeded its wall limit") {
        Diagnostic::Z3Timeout
    } else if starts("Z3 did not conclusively answer") {
        Diagnostic::Z3Inconclusive
    } else if starts("Z3 ")
        || starts("start Z3")
        || starts("write Z3 query")
        || starts("wait for Z3")
    {
        Diagnostic::Z3ExecutionError
    } else if starts("File exists") {
        Diagnostic::ArtifactWriteFailed
    } else {
        Diagnostic::Unknown
    }
}

/// A short next step. Shown beside the original message, never instead of it.
pub fn hint(code: Diagnostic, message: &str) -> Option<&'static str> {
    Some(match code {
        Diagnostic::Z3Counterexample => "Some successful call breaks an `ensures`. Upstream does not print the values. Inspect the exported SMT-LIB query, or tighten the property or the `require` conditions.",
        Diagnostic::Z3Infeasible => "No call can ever succeed under these conditions. Look for `require` statements that contradict each other or the policy.",
        Diagnostic::Z3Timeout | Diagnostic::Z3Inconclusive => "This is not a proof. Simplify the postcondition or split it into several, then try again.",
        Diagnostic::Z3NotFound => "Install Z3 or pass --z3. `pruvstudio doctor` shows what was probed.",
        Diagnostic::NoPostconditions => "Add an `ensures` to the contract, or pass --skip-verify to leave verification out explicitly.",
        Diagnostic::InvalidParameters => "Parameters are one JSON object. u64 values are decimal strings such as \"1000\", addresses are \"o1…\", and names must match the source exactly.",
        Diagnostic::CompilerRejected if message.contains("16 instructions") => "ABI 3 programs have at most 16 instructions. Combine updates or move fixed limits into the policy block.",
        Diagnostic::CompilerRejected if message.contains("scratch registers") => "Only two scratch registers exist. Split the expression across statements or use simpler comparisons.",
        Diagnostic::CompilerRejected if message.contains("persistent state registers") => "ABI 3 stores two u64 values per contract. Derive the third from the context or drop it.",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn output(code: i32, stdout: &str, stderr: &str) -> Output {
        Output {
            end: End::Exited(Some(code)),
            stdout: stdout.into(),
            stderr: stderr.into(),
            duration: Duration::ZERO,
        }
    }

    fn code(stderr: &str) -> Diagnostic {
        let verdict = judge(
            Command::Verify,
            Path::new("/w/a.pruv"),
            Some(Path::new("/w/p.json")),
            &output(1, "", stderr),
        );
        match verdict {
            Verdict::Rejected(code, _) => code,
            other => panic!("{other:?}"),
        }
    }

    /// Messages recorded from pruv 0.1.0 at the qualified commit.
    #[test]
    fn recorded_messages_are_classified() {
        use Diagnostic::*;
        for (message, expected) in [
            ("postcondition violated by a successful integer execution", Z3Counterexample),
            ("integer program has no successful execution", Z3Infeasible),
            ("declare at least one ensures postcondition", NoPostconditions),
            ("start Z3: No such file or directory (os error 2)", Z3NotFound),
            ("start Z3: Permission denied (os error 13)", Z3ExecutionError),
            ("Z3 did not conclusively answer both queries", Z3Inconclusive),
            ("Z3 exceeded its wall limit", Z3Timeout),
            ("Z3 failed: boom\n", Z3ExecutionError),
            ("/w/a.pruv:46:1: compiled program exceeds ABI 3's 16 instructions", CompilerRejected),
            ("/w/a.pruv:2:11: missing parameter 'spending_key'", InvalidParameters),
            ("/w/a.pruv:unknown parameter 'x'", InvalidParameters),
            (
                "/w/a.pruv:6:11: u64 parameters require canonical decimal JSON strings",
                InvalidParameters,
            ),
            ("/w/p.json:key must be a string at line 1 column 2", InvalidParameters),
            ("File exists (os error 17)", ArtifactWriteFailed),
            ("something new", Unknown),
        ] {
            assert_eq!(code(&format!("pruv: {message}")), expected, "{message}");
        }
    }

    #[test]
    fn contract_text_cannot_pick_its_own_classification() {
        assert_eq!(
            code(
                "pruv: /w/a.pruv:1:1: unknown name 'Z3 exceeded its wall limit missing parameter '"
            ),
            Diagnostic::CompilerRejected
        );
    }

    #[test]
    fn success_needs_exit_zero_and_a_recognised_result() {
        let source = Path::new("a");
        let line = "A: 2 postconditions verified for every successful ABI 3 integer execution\n";
        assert!(matches!(
            judge(Command::Verify, source, None, &output(0, line, "")),
            Verdict::Accepted(_)
        ));
        assert!(matches!(
            judge(Command::Verify, source, None, &output(0, "", "")),
            Verdict::Broken(..)
        ));
        assert!(matches!(
            judge(Command::Verify, source, None, &output(1, line, "")),
            Verdict::Broken(..)
        ));
        assert!(matches!(
            judge(Command::Verify, source, None, &output(2, "", "error: x")),
            Verdict::Broken(..)
        ));
        assert!(matches!(
            judge(Command::Check, source, None, &output(0, "A: ABI 4, 1/32 instructions\n", "")),
            Verdict::Broken(..)
        ));
        let mut late = output(0, line, "");
        late.end = End::TimedOut;
        assert!(matches!(judge(Command::Verify, source, None, &late), Verdict::Broken(..)));
    }
}
