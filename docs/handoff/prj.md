# Pruv Studio
## Project brief

**Track:** Developer Tools & Data  
**Project name:** Pruv Studio  
**Product category:** Developer testing and verification workspace for Parano1d Pruv contracts  
**Status:** Selected concept. Research and implementation details require independent validation.

## 1. Executive summary

Pruv Studio is a developer workspace for checking, verifying, building, and testing Parano1d Pruv contracts through the official toolchain.

The product addresses a practical workflow problem. Pruv already has a compiler, a local postcondition verifier backed by Z3, a contract CLI/RPC workflow, native tests, and documented live scenarios. These capabilities exist across separate commands, binaries, fixtures, environment variables, and test procedures. Pruv Studio should make the workflow easier to configure, run, understand, repeat, and share.

Pruv Studio is an orchestration and reporting layer. It must call the official compiler, verifier, CLI, node, and test tools. It must not replace their consensus-critical behavior or implement a second Pruv compiler or proof system.

## 2. Problem

A developer working with Pruv needs to understand and coordinate several steps:

- Build or locate the Pruv compiler.
- Prepare a valid parameter file.
- Run syntax, type, policy, and native-resource checks.
- Run Z3-backed postcondition verification.
- Build a contract definition.
- Use the contract CLI and local JSON-RPC workflow where needed.
- Run native tests and, where prerequisites exist, live multi-process scenarios.
- Understand whether a failed check came from source code, parameters, missing tools, an unavailable runtime, a failed assertion, a stale review, or an incomplete test environment.
- Preserve logs, tool versions, hashes, generated definitions, receipts, and test reports.

Parano1d's own documentation describes unit/crate tests, cross-crate tests, Z3 tests, source/native differential tests, and live scenarios. Some live scenarios require stopped qualification fixtures, matching binaries, an isolated proof bank, fresh output directories, and a loopback-only network namespace. A developer-facing workflow should make these prerequisites visible instead of hiding them.

## 3. Product vision

Give Pruv developers one clear place to run trustworthy checks and scenarios, understand failures, and produce reproducible evidence.

Pruv Studio should make it easy to answer:

1. Did my Pruv source pass the official compiler?
2. Did its declared postconditions pass the official Z3 verifier?
3. Did the official compiler produce the expected contract definition?
4. Which scenario checks passed, failed, were skipped, or were blocked by missing prerequisites?
5. What exact source, parameters, tool versions, commands, and environment produced this report?
6. Can another developer or CI job reproduce the result?

## 4. Target users

### Primary users
- Developers writing Pruv source.
- Developers integrating ABI 3 contracts into Parano1d applications.
- Contributors testing Pruv compiler and contract workflows.
- Teams maintaining Pruv examples, templates, and contract applications.

### Secondary users
- Reviewers who need clear evidence for a contract change.
- CI maintainers who want repeatable validation.
- Educators and hackathon teams learning the Pruv workflow.

## 5. Core value

Pruv Studio organizes existing tools into a discoverable, repeatable workflow. It should reduce setup mistakes, expose missing prerequisites early, make failure output understandable, and create portable reports.

It must preserve the distinction between:
- source-level checks;
- Z3 postcondition verification;
- contract definition generation;
- local runtime and RPC checks;
- live network scenario tests;
- receipt verification;
- current State queries.

A successful receipt verification does not establish that its output remains unspent. A historical receipt and current spendability are different facts. Pruv Studio must present these separately.

## 6. Product principles

1. **Official tools remain authoritative.** Do not reimplement compiler, verifier, node, RPC, or consensus logic.
2. **Evidence over decoration.** Every result must link to the command, input, tool version, exit status, and captured output.
3. **No fake success.** Missing prerequisites must show as blocked or skipped, never passed.
4. **Reproducibility by default.** Save stable run metadata and artifacts.
5. **Safe local execution.** Default to local workspaces, loopback-only RPC, temporary test data, and no mainnet transactions.
6. **Explicit review before authorization.** Never silently authorize a changed contract call or stale preview.
7. **Clear separation of test layers.** A compiler check is not a live network test.
8. **Expandable, not overbuilt.** Deliver a useful first workflow before adding advanced IDE features.

## 7. Product scope

### Initial product scope
- Workspace selection and validation.
- Toolchain and prerequisite detection.
- Pruv source and parameter file selection.
- Official `pruv check`, `pruv verify`, `pruv build`, and, where appropriate, `pruv smt` orchestration.
- Scenario definitions and execution.
- A first-party scenario pack covering useful positive and negative contract cases.
- Clear run status, step-level output, logs, and diagnostics.
- JSON and HTML report export.
- CLI entry point for repeatable local and CI use.
- CI example or reusable workflow.
- Safe handling of local paths, temporary directories, environment variables, and secrets.

### Candidate scenario coverage
The initial suite should be evidence-led and validated against the current upstream implementation. Start with:
- valid budget contract;
- source or parameter validation failure;
- Z3 property that holds;
- deliberately false postcondition;
- infeasible or inconclusive verification;
- native instruction/register budget exceeded;
- arithmetic overflow or underflow;
- unauthorized call;
- wrong slot or creation identifier;
- payout ceiling violation;
- recipient mismatch;
- fee ceiling violation;
- early close rejection;
- stale review rejection;
- valid payout and successor;
- deadline recovery and close;
- receipt verification;
- receipt verification after pruning/restart, only when the documented fixture and environment are available.

Do not claim every case is runnable on every machine. Detect prerequisites and report the exact reason for a blocked scenario.

### Explicit non-goals for the first release
- A replacement Pruv compiler.
- A replacement Z3 solver or proof engine.
- A new consensus opcode, ABI, or node protocol.
- A general-purpose smart-contract IDE for other chains.
- A hosted CI service.
- Mainnet deployment or wallet custody.
- A new wallet or NFT marketplace.
- A generic blockchain explorer.
- Automatic signing or transaction authorization.
- A language server, autocomplete engine, or full VS Code extension unless independent research shows it is essential and the MVP remains achievable.

## 8. Product experience

A developer should be able to:

1. Open Pruv Studio.
2. Select a local project or workspace.
3. Run a setup check.
4. See which required tools are installed and which are missing.
5. Select a `.pruv` file and its parameter JSON.
6. Run a quick validation workflow.
7. Review each step and its diagnostic output.
8. Run a scenario suite when its prerequisites are met.
9. Inspect the report, generated definition, logs, and hashes.
10. Export a report or run the same suite from the CLI/CI.

The interface must explain the difference between `Passed`, `Failed`, `Skipped`, `Blocked`, and `Not Run`.

## 9. Success measures

Measure product quality using observable outcomes:
- A new user identifies missing prerequisites without reading scattered setup notes.
- A valid example completes the official compiler and verifier workflow.
- An invalid example produces an actionable failure linked to the exact step.
- A scenario suite produces a machine-readable report.
- Re-running the same inputs records comparable metadata and outputs.
- CI exits non-zero for failed required checks.
- The product never labels a skipped or blocked scenario as passed.
- No wallet secret or sensitive authorization material appears in reports or logs.

Do not invent download, adoption, or performance targets. Establish baselines during testing.

## 10. Constraints and known technical facts to validate

The following are documented facts at the time this brief was prepared. Re-check them against current official documentation and source before implementation:

- Pruv compiles to the existing Parano1d contract ABI 3.
- ABI 3 is bounded to 16 instructions, two persistent `u64` registers, and two scratch registers.
- Pruv exposes `check`, `verify`, `build`, and `smt` workflows in its documentation.
- `verify` uses local Z3 and fails closed for counterexamples, infeasible programs, missing solver, solver errors, or timeouts.
- Pruv does not support functions, loops, or cross-contract calls in the documented grammar.
- Contract operations use local JSON-RPC methods under the `paranoid_` namespace.
- Contract methods require local owner scope. Funding, previews, and calls require `runtime_available = true`.
- Contract-call submission is review-bound. The approved transaction ID, call height, authority, and recovery context must match.
- Contract receipts use dedicated verification/import methods and are distinct from ordinary payment receipts.
- Existing live Pruv scenarios require specific fixtures and isolated loopback execution.

## 11. Risks

| Risk | Response |
| --- | --- |
| Upstream CLI or RPC changes | Version adapters, capability checks, and integration tests |
| Live tests require complex fixtures | Separate quick checks from advanced live scenarios; explain prerequisites |
| False confidence from partial checks | Explicit test-layer labels and honest status semantics |
| Secrets leak into logs | Redaction, allowlisted environment, safe fixtures, log review |
| Existing Parano1d tests are duplicated | Wrap or invoke existing tests where appropriate; add only missing developer-facing value |
| UI scope grows too early | CLI and core runner first; add UI after a verified end-to-end workflow |
| Toolchain versions differ | Capture versions and hashes; report compatibility |
| Test execution mutates user data | Fresh isolated work directories and explicit destructive-operation safeguards |

## 12. Decisions that require research, not assumptions

The implementation agent must determine:
- Whether the first release should be CLI-first, desktop/local web UI, or both.
- Which runtime and UI framework best fit the existing repository and team workflow.
- Whether the official CLI offers stable machine-readable output for each required operation.
- Whether the runner should call existing Python live scripts directly or use a new adapter around them.
- How fixture provisioning should work without copying or modifying user data.
- Which report format and schema are best for CI interoperability.
- Which platforms must be supported.
- Whether an existing Pruv extension, community tool, or planned upstream feature already covers part of this scope.
- Whether the name Pruv Studio has naming or trademark conflicts relevant to publication.

Document each decision with evidence and trade-offs. Do not invent answers.

## 13. Current recommendation

Build Pruv Studio as a thin orchestration and reporting layer around the official Pruv toolchain.

Start with:
1. prerequisite detection;
2. compiler and Z3 workflow;
3. scenario runner;
4. structured results and report export;
5. CLI/CI integration;
6. a focused interface if the end-to-end runner is stable.

Do not start with a new compiler, custom proof logic, broad SDK rewrite, or large IDE feature set.
