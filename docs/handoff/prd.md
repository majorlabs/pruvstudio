> **Status, 24 December 2026.** This is the original brief, followed by the
> implementation. Section 11's acceptance tests: 1 to 9, 12 to 15 and 17 are met
> and tested. 16 is met: the first CI run passed and published its reports. 10 and 11 (stale
> preview, receipt API) are not met: they need contract calls, which this release
> does not make. 18 has not been tried by a second developer. FR-012 (UI) is
> built as a local page, `pruvstudio ui`; tool paths and timeouts are still set
> with flags, not on the page. FR-015's protocol discovery and FR-016 apply only once RPC is used.
> In FR-007, scenarios have a timeout but no other resource limits, and
> `Skipped` arises only from `--skip-verify`. `RPC_SCOPE_DENIED` and `STALE_REVIEW` are unused for the same reason.

# Pruv Studio
## Product requirements document

**Track:** Developer Tools & Data  
**Product:** Pruv Studio  
**Document status:** Initial product requirements. The coding agent must independently verify technical assumptions before implementation.

## 1. Product statement

Pruv Studio is a local-first developer testing workspace for Parano1d Pruv contracts. It orchestrates the official Pruv compiler, Z3-backed verification, contract tooling, and supported test scenarios. It presents clear diagnostics and produces reproducible reports.

Pruv Studio does not replace any consensus-critical or proof-critical Parano1d component.

## 2. User problem

Pruv development involves multiple tools and distinct validation layers. Developers need to know which tools are installed, how to configure inputs, which checks ran, why a step failed, and whether a report represents static validation or a live contract lifecycle test.

Existing upstream documentation already describes significant tests. The product opportunity is to package the workflow into a reliable developer experience without duplicating upstream test logic.

## 3. Goals

- Make setup and toolchain readiness visible.
- Run official Pruv checks and verification from one workflow.
- Run curated contract scenarios with honest prerequisite handling.
- Explain errors with actionable context.
- Preserve logs, input hashes, tool versions, and artifacts.
- Export JSON and HTML reports.
- Support CLI and CI automation.
- Keep test execution local and safe by default.

## 4. Non-goals

- Implementing a new Pruv compiler or interpreter.
- Implementing Z3 or replacing the upstream verifier.
- Changing Parano1d consensus, ABI, opcodes, authorization, or node behavior.
- Signing or broadcasting mainnet transactions.
- Storing wallet master secrets or spending keys.
- Building a general blockchain IDE or explorer.
- Claiming arbitrary formal verification beyond the properties checked by the official verifier.
- Treating a valid historical receipt as proof of current spendability.
- Replacing the upstream native or live test suite.

## 5. Personas and jobs to be done

### Pruv author
"I want to check my source and parameters, understand compiler errors, verify declared properties, and inspect the generated definition."

### Contract integrator
"I want to test the lifecycle and policy branches I depend on, including expected failures, without manually coordinating every command."

### Reviewer
"I want a report showing exactly what ran, what passed, what failed, what was skipped, and which source and tool versions produced the result."

### CI maintainer
"I want a deterministic command that exits non-zero on required failures and exports a report artifact."

## 6. Functional requirements

Priority labels:
- P0: required for the first usable release.
- P1: important follow-up after the core workflow works.
- P2: future enhancement.

### FR-001: Workspace management (P0)
- The user must select a workspace directory.
- The product must display the selected path.
- The product must validate that the path exists and is readable.
- The product must not silently scan unrelated directories.
- The user must be able to change the workspace.
- The runner must reject path traversal and unsafe output destinations.

Acceptance:
- Invalid paths produce a clear error.
- The selected workspace is visible before execution.
- Generated artifacts stay inside a designated output directory unless the user explicitly chooses another safe destination.

### FR-002: Toolchain detection (P0)
Detect and report availability and version for relevant dependencies, based on actual implementation requirements:
- Rust/Cargo toolchain;
- Pruv compiler binary or ability to build it from source;
- Z3 executable;
- Parano1d CLI;
- node binary and isolated test fixture for live scenarios;
- Python and required system tools for upstream live scripts;
- optional Git and CI tooling.

Do not mark a tool as installed based only on a filename. Run safe version/help probes and validate expected behavior.

Acceptance:
- Each dependency shows `Ready`, `Missing`, `Unsupported`, or `Version mismatch`.
- Each failed probe explains how the user should resolve it, using verified official installation guidance.
- The setup check does not start a node, mine blocks, create transactions, or modify a wallet.

### FR-003: Pruv source and parameter selection (P0)
- Support `.pruv` source files.
- Support the official parameter JSON format.
- Validate file readability and JSON syntax before invoking tools.
- Show the selected source and parameter paths.
- Never silently rewrite source or parameter files.
- Do not display secret values in logs or reports.
- Support multiple named configurations only after the first configuration path is stable.

Acceptance:
- Invalid JSON is caught before compiler invocation.
- The user can inspect the exact file paths used.
- Parameter values are redacted where the product classifies them as sensitive.

### FR-004: Official compiler checks (P0)
Orchestrate the official `pruv check` command.

Expected responsibilities:
- Invoke the official binary or a verified build of the official crate.
- Capture stdout, stderr, exit code, duration, command arguments, and tool version.
- Preserve source and parameter hashes.
- Parse structured output only if the official CLI provides a stable format. Otherwise preserve raw output and build a cautious parser with fixture tests.
- Never infer success from the absence of an error string. Use exit status and documented semantics.

Acceptance:
- A valid upstream example passes.
- A malformed source or invalid parameter fails.
- A native instruction/register limit failure is surfaced with the relevant diagnostic.
- The original source file remains unchanged.

### FR-005: Z3 verification (P0)
Orchestrate the official `pruv verify` command with a detected local Z3 executable.

Requirements:
- Distinguish a successful conclusive verification from a failed property.
- Distinguish counterexample, infeasible program, missing Z3, solver error, and timeout when the upstream output supports the distinction.
- Preserve the command output and verification metadata.
- Do not claim the tool proves arbitrary application-level correctness.
- Explain that a per-call postcondition does not alone establish a global reachable-state bound. Initial-state and inductive-preservation reasoning may also be required.

Acceptance:
- A known valid property passes.
- A deliberately false property fails.
- Missing Z3 is `Blocked` or `Failed` according to the defined status contract, never `Passed`.
- A timeout is not treated as proof.

### FR-006: Definition build (P0)
Orchestrate official `pruv build` and save the resulting definition to a unique run artifact path.

Requirements:
- Never overwrite a user file.
- Record output path and SHA-256 hash.
- Validate generated JSON before making it available to later steps.
- Keep the generated definition tied to the source and parameter hashes used to create it.

Acceptance:
- The generated definition is valid JSON.
- Existing files are not overwritten.
- The report records the exact generated artifact.

### FR-007: Scenario runner (P0)
Create a scenario model that represents a sequence of validated steps.

Each scenario must define:
- stable ID and display name;
- purpose;
- prerequisite checks;
- input fixtures;
- commands or adapters used;
- expected result;
- cleanup procedure;
- timeout and resource limits;
- artifact outputs;
- whether the scenario is safe for default local execution.

Initial scenario categories:
1. compiler and parameter validation;
2. Z3 property verification;
3. definition build;
4. policy and authorization negative cases;
5. payout and fee boundaries;
6. deadline and recovery lifecycle;
7. receipt verification;
8. live pruning/restart/receipt recovery.

The implementation agent must inspect upstream tests before defining scenarios. Reuse existing tests or scripts when appropriate. Do not copy test behavior inaccurately or create duplicate test logic without a reason.

Acceptance:
- Every scenario reports `Passed`, `Failed`, `Skipped`, `Blocked`, or `Not Run`.
- A missing fixture produces `Blocked` with exact missing prerequisites.
- A deliberately inapplicable optional test produces `Skipped` with a reason.
- A failed required step causes the suite result to fail.
- A suite cannot pass if a required scenario failed or was silently omitted.

### FR-008: Test result model (P0)
Every run must record:
- run ID;
- start and finish time;
- workspace identity;
- source and parameter file hashes;
- tool versions and binary hashes where practical;
- scenario and step IDs;
- exact executable and safe argument representation;
- exit code;
- stdout/stderr or references to stored logs;
- duration;
- status;
- failure classification;
- generated artifacts;
- environment capability summary;
- cleanup status.

Do not record wallet secrets, private keys, authorization capsules, bearer tokens, or unredacted sensitive environment variables.

### FR-009: Reports (P0)
- Generate JSON report with a documented, versioned schema.
- Generate an HTML report from the same normalized result model.
- Show suite-level and step-level status.
- Include run metadata, toolchain details, source hashes, duration, errors, and artifact links.
- Include clear labels for static checks, formal postcondition checks, local integration tests, and live scenarios.
- Do not call a report a security audit or proof of full application correctness.

Acceptance:
- JSON is valid and schema-versioned.
- HTML is usable without a running node.
- Report generation works after failed runs.
- Reports redact sensitive values.

### FR-010: CLI (P0)
Provide a non-interactive command interface for:
- environment doctor;
- source check;
- verification;
- definition build;
- scenario list;
- scenario run;
- full suite run;
- report export.

Exact command names are a design decision. Validate naming and CLI framework through research and repository inspection.

Acceptance:
- CI execution does not require interactive prompts.
- Exit codes are documented.
- A machine-readable report path is printed.
- The CLI returns non-zero for required failures.

### FR-011: CI integration (P1)
- Provide a minimal GitHub Actions example or reusable workflow.
- Install or locate the verified toolchain.
- Run quick checks and selected deterministic scenarios.
- Upload JSON/HTML reports as artifacts.
- Avoid production secrets and wallet credentials.
- Do not attempt live scenarios unless the runner provisions a documented isolated environment safely.

Acceptance:
- CI succeeds on a valid fixture.
- CI fails on an intentionally invalid source or property.
- Report artifacts remain available after failure.

### FR-012: UI (P1, subject to architecture validation)
If a UI is selected:
- Workspace overview.
- Setup/doctor screen.
- Source and parameter selection.
- Run configuration.
- Live step status.
- Run detail and diagnostics.
- Report viewer and export.
- Scenario catalog.
- Toolchain settings.

The UI must not be built ahead of a working runner. The agent must decide whether a local web UI, desktop shell, or CLI-only first release best fits the repository and hackathon deliverable.

### FR-013: Reproducibility (P0)
- Each run must use an isolated output directory.
- Record source, parameters, toolchain versions, and binary hashes.
- Record environment checks.
- Allow a user to rerun a scenario with the same inputs.
- Never mutate upstream fixture data.
- Copy fixtures only using the documented upstream process and only into fresh directories.

### FR-014: Safe execution (P0)
- Do not access mainnet by default.
- Do not broadcast transactions.
- Do not request or store wallet secrets.
- Keep RPC connections loopback-only unless a later, separately reviewed feature requires otherwise.
- Use argument arrays with process APIs, not shell-string concatenation.
- Apply timeouts and process cleanup.
- Restrict environment variables to an explicit allowlist.
- Redact sensitive output.
- Validate paths and reject symlink/path traversal escapes where relevant.
- Use temporary data directories for integration tests.
- Clearly label any operation that writes to a node or local wallet.

### FR-015: Upstream compatibility (P0)
- Detect ABI version and runtime capability using official protocol discovery.
- Detect whether the local runtime is available before offering funding, preview, or call tests.
- Do not hardcode activation height or block limits.
- Read current values from official docs and/or node protocol responses.
- Handle unknown future ABI versions by disabling incompatible operations and explaining the reason.

### FR-016: Review-bound contract calls (P0 if calls are implemented)
- Use official preview output.
- Preserve the preview's transaction ID, call height, authority, and recovery context.
- Bind submission to the exact preview using the official expected fields.
- Require a fresh preview when any bound value changes.
- Never authorize a modified body after preview.
- Treat submission as distinct from block confirmation.
- Verify receipts using contract-specific methods, not ordinary payment receipt methods.

### FR-017: Accessibility and usability (P1)
- Keyboard navigation for all primary workflows.
- Clear text labels and status icons.
- Do not rely on color alone for pass/fail.
- Show complete error output with a readable summary.
- Make long logs searchable and copyable.

## 7. Status contract

Use a single shared status vocabulary.

| Status | Meaning |
| --- | --- |
| `Passed` | The step ran and met its declared expected result |
| `Failed` | The step ran and did not meet its expected result |
| `Blocked` | The step could not run because a required prerequisite was unavailable |
| `Skipped` | The step was intentionally not run under a documented rule |
| `Not Run` | The step has not started |

A suite is `Passed` only when all required steps pass. A blocked required step must prevent a green suite result. The product may show a separate `Passed with optional skips` presentation only if the user can see every skipped step and its reason.

## 8. UX requirements

- Keep the first workflow obvious: select workspace, check setup, select source/params, run checks.
- Separate quick checks from live scenarios.
- Show prerequisites before starting expensive or multi-process tests.
- Display progress by step.
- Keep raw logs accessible.
- Present a concise human-readable diagnostic with the original output nearby.
- Explain the meaning and limits of each test category.
- Make report export visible after every run, including failures.

## 9. Data and report model

The agent should implement a versioned model with at least these conceptual entities:

- `Workspace`: root path and workspace metadata.
- `ToolchainProbe`: tool name, path, version, status, probe output.
- `SourceSnapshot`: source path, hash, size, modification metadata.
- `ParameterSnapshot`: parameter path, hash, redaction metadata.
- `Suite`: stable suite ID, version, required/optional classification.
- `Scenario`: stable ID, prerequisites, steps, expected outcomes.
- `Run`: run ID, start/end time, environment, final status.
- `StepResult`: command, result, exit code, duration, diagnostics.
- `Artifact`: type, path, hash, media type, redaction status.
- `Report`: schema version, run reference, export paths.

Use stable IDs. Avoid storing secret material. The exact database or file-storage choice is open pending research.

## 10. Error handling

Classify errors where evidence permits:
- `TOOL_NOT_FOUND`
- `TOOL_VERSION_UNSUPPORTED`
- `INVALID_WORKSPACE`
- `INVALID_SOURCE`
- `INVALID_PARAMETERS`
- `COMPILER_REJECTED`
- `Z3_NOT_FOUND`
- `Z3_COUNTEREXAMPLE`
- `Z3_INFEASIBLE`
- `Z3_TIMEOUT`
- `Z3_EXECUTION_ERROR`
- `RUNTIME_UNAVAILABLE`
- `FIXTURE_MISSING`
- `RPC_SCOPE_DENIED`
- `STALE_REVIEW`
- `SCENARIO_TIMEOUT`
- `PROCESS_START_FAILED`
- `ARTIFACT_WRITE_FAILED`
- `CLEANUP_FAILED`
- `UNKNOWN`

Do not invent an error class based on ambiguous output. Preserve raw output and use `UNKNOWN` when necessary.

## 11. Acceptance test plan

The MVP is accepted only when:

1. Setup doctor detects required tools and reports missing tools accurately.
2. A valid Pruv source passes official `check`.
3. A valid declared postcondition passes official `verify`.
4. A false postcondition does not pass.
5. A missing Z3 executable is reported as blocked or failed, never success.
6. A valid source builds a definition.
7. An existing output file is never silently overwritten.
8. A scenario with missing fixture reports blocked and explains why.
9. A negative contract scenario detects the expected rejection.
10. A stale preview cannot be submitted as though it were current.
11. Contract receipt verification uses the correct contract receipt API.
12. JSON and HTML reports are generated for both successful and failed runs.
13. Reports contain source hashes, tool versions, command outcomes, and artifact references.
14. Sensitive values are redacted.
15. CLI exits non-zero when required checks fail.
16. CI publishes reports and fails correctly on a failing fixture.
17. Test runs use isolated temporary data and do not mutate user or production data.
18. A second developer can follow the README and reproduce the quick-check workflow.

## 12. Release gates

### Gate A: Toolchain proof
- Build or locate official Pruv compiler.
- Run `check`, `verify`, `build`, and `smt` against upstream examples.
- Confirm Z3 detection and error behavior.

### Gate B: Scenario proof
- Run one positive and multiple negative scenarios.
- Verify statuses and artifacts.
- Confirm blocked prerequisite handling.

### Gate C: Live integration proof
- Only proceed with documented isolated fixtures, matching binaries, loopback-only networking, and fresh directories.
- Do not use production wallets or mainnet.
- Verify cleanup and receipt artifacts.

### Gate D: Report and CI proof
- Validate report schema.
- Run CLI non-interactively.
- Demonstrate CI pass and fail behavior.

### Gate E: Demo readiness
- Demonstrate a real source file and real toolchain.
- Show a passing check and a meaningful failing check.
- Show the report and evidence.
- Do not use hardcoded fake results or prerecorded terminal output as live functionality.

## 13. Open decisions

The agent must research and document:
- UI form and implementation stack.
- Supported operating systems.
- CLI output parsing strategy.
- Fixture distribution and setup.
- Report schema and CI conventions.
- Scenario plugin format, if one is needed.
- Whether a TypeScript API wrapper adds value or duplicates official Rust authorization.
- Whether an extension or language server should be a future milestone.
- Project name availability.

Do not block a useful CLI-first implementation on optional UI decisions. Do not build speculative features before the core workflow passes.
