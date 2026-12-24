//! Versioned scenario definitions. They are data: a step names an adapter and
//! its inputs, never a command line.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    model::{Diagnostic, Layer},
    pruv::Command,
};

pub const SCENARIO_SCHEMA: &str = "1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prerequisite {
    Pruv,
    Z3,
    Cargo,
    Parano1dSrc,
    LiveFixture,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SolverKind {
    #[default]
    Detected,
    /// A path that does not exist.
    Missing,
    /// A stand-in that answers `unknown`.
    Inconclusive,
    /// A stand-in that exits with an error.
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Pruv {
        command: Command,
        /// Relative to the scenario file.
        source: String,
        params: Option<String>,
        #[serde(default)]
        solver: SolverKind,
        /// Put a file where the output should go; it must survive untouched.
        #[serde(default)]
        output_exists: bool,
    },
    /// Run one named test from the Parano1d checkout.
    UpstreamTest {
        package: String,
        /// Integration test target; the library's unit tests when absent.
        target: Option<String>,
        test: String,
    },
    /// Report what an upstream live script would need. It is not executed.
    LiveScript { script: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Accepted,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub outcome: Outcome,
    /// Mandatory for `rejected`: a contract must fail for the intended reason.
    pub diagnostic: Option<Diagnostic>,
    /// Text the official message must contain.
    pub message_contains: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioStep {
    pub id: String,
    pub title: String,
    pub action: Action,
    pub expect: Expect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub suite: String,
    pub title: String,
    pub purpose: String,
    pub category: String,
    pub layer: Layer,
    pub required: bool,
    /// Runs without network, node, wallet or long builds.
    pub safe_by_default: bool,
    pub prerequisites: Vec<Prerequisite>,
    pub timeout_secs: u64,
    /// Where the behaviour under test is defined or already covered upstream.
    pub provenance: String,
    pub cleanup: String,
    pub steps: Vec<ScenarioStep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema_version: String,
    pub scenarios: Vec<Scenario>,
}

fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn rust_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"_:-".contains(&b))
}

impl Catalog {
    pub fn parse(text: &str) -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if catalog.schema_version != SCENARIO_SCHEMA {
            return Err(format!(
                "scenario schema {} is not supported; expected {SCENARIO_SCHEMA}",
                catalog.schema_version
            ));
        }
        let mut seen = BTreeSet::new();
        for scenario in &catalog.scenarios {
            let bad = |why: &str| Err(format!("scenario '{}': {why}", scenario.id));
            if !identifier(&scenario.id) || !identifier(&scenario.suite) {
                return bad("IDs and suites use lowercase letters, digits and '-'");
            }
            if !seen.insert(&scenario.id) {
                return bad("duplicate ID");
            }
            if scenario.steps.is_empty() {
                return bad("has no steps");
            }
            if !(1..=7200).contains(&scenario.timeout_secs) {
                return bad("timeout_secs must be 1 to 7200");
            }
            let mut steps = BTreeSet::new();
            for step in &scenario.steps {
                if !identifier(&step.id) || !steps.insert(&step.id) {
                    return bad("step IDs must be valid and unique");
                }
                if (step.expect.outcome == Outcome::Rejected) != step.expect.diagnostic.is_some() {
                    return bad("a rejected step names its diagnostic; an accepted step has none");
                }
                let needs: &[Prerequisite] = match &step.action {
                    Action::Pruv {
                        command: Command::Verify, solver: SolverKind::Detected, ..
                    } => &[Prerequisite::Pruv, Prerequisite::Z3],
                    Action::Pruv { command, solver, output_exists, .. } => {
                        if *solver != SolverKind::Detected && *command != Command::Verify {
                            return bad("only verify uses a solver");
                        }
                        if *output_exists && !matches!(command, Command::Build | Command::Smt) {
                            return bad("only build and smt write output");
                        }
                        &[Prerequisite::Pruv]
                    }
                    Action::UpstreamTest { package, target, test } => {
                        if ![package, test].into_iter().chain(target).all(|name| rust_name(name)) {
                            return bad("package, target and test must be plain Rust names");
                        }
                        &[Prerequisite::Cargo, Prerequisite::Parano1dSrc]
                    }
                    Action::LiveScript { .. } => &[Prerequisite::LiveFixture],
                };
                if let Some(missing) =
                    needs.iter().find(|need| !scenario.prerequisites.contains(need))
                {
                    return bad(&format!(
                        "step '{}' needs the undeclared prerequisite {missing:?}",
                        step.id
                    ));
                }
            }
        }
        Ok(catalog)
    }

    pub fn builtin() -> Self {
        Self::parse(include_str!("../scenarios/catalog.json")).expect("built-in catalog is valid")
    }
}

/// Fixtures are compiled in, so the built-in catalog always matches the binary.
pub const FIXTURES: [(&str, &str); 11] = [
    ("spending_cap.pruv", include_str!("../scenarios/fixtures/spending_cap.pruv")),
    ("false_property.pruv", include_str!("../scenarios/fixtures/false_property.pruv")),
    ("infeasible.pruv", include_str!("../scenarios/fixtures/infeasible.pruv")),
    ("syntax_error.pruv", include_str!("../scenarios/fixtures/syntax_error.pruv")),
    (
        "too_many_instructions.pruv",
        include_str!("../scenarios/fixtures/too_many_instructions.pruv"),
    ),
    ("too_many_registers.pruv", include_str!("../scenarios/fixtures/too_many_registers.pruv")),
    ("constant_overflow.pruv", include_str!("../scenarios/fixtures/constant_overflow.pruv")),
    ("missing_policy.pruv", include_str!("../scenarios/fixtures/missing_policy.pruv")),
    ("params.json", include_str!("../scenarios/fixtures/params.json")),
    ("params_missing.json", include_str!("../scenarios/fixtures/params_missing.json")),
    ("params_number.json", include_str!("../scenarios/fixtures/params_number.json")),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_catalog_is_valid_and_uses_only_shipped_fixtures() {
        for scenario in Catalog::builtin().scenarios {
            for step in scenario.steps {
                if let Action::Pruv { source, params, .. } = step.action {
                    for file in [Some(source), params].into_iter().flatten() {
                        assert!(FIXTURES.iter().any(|(name, _)| *name == file), "{file}");
                    }
                }
            }
        }
    }

    #[test]
    fn unsafe_or_vague_definitions_are_refused() {
        let good = serde_json::to_value(Catalog::builtin()).unwrap();
        let tamper = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut value = good.clone();
            change(&mut value);
            Catalog::parse(&value.to_string())
        };
        assert!(tamper(&|_| {}).is_ok());
        assert!(tamper(&|v| v["schema_version"] = "2".into()).is_err());
        assert!(tamper(&|v| v["scenarios"][0]["shell"] = "rm".into()).is_err());
        assert!(tamper(&|v| v["scenarios"][0]["id"] = "../x".into()).is_err());
        assert!(tamper(&|v| v["scenarios"][1]["id"] = v["scenarios"][0]["id"].clone()).is_err());
        assert!(tamper(&|v| v["scenarios"][0]["steps"] = serde_json::json!([])).is_err());
        assert!(tamper(&|v| v["scenarios"][0]["prerequisites"] = serde_json::json!([])).is_err());
        assert!(
            tamper(&|v| v["scenarios"][0]["steps"][0]["expect"]["outcome"] = "rejected".into())
                .is_err()
        );
    }
}
