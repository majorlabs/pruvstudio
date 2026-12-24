> **As built, 24 December 2026.** This is the original proposal. The UI is
> a local page (`pruvstudio ui`), and there is no RPC adapter (section 3.7). State lives in
> `.pruvstudio/`, and there is no `run.json` or workspace configuration file:
> `report.json` is the only record, and settings are flags. Every run continues
> after a failure as far as its inputs allow; this is not configurable per suite.
> Scenario files have no fields for artifact expectations or a supported toolchain
> range (section 6). Reasons are in [`../decisions.md`](../decisions.md).

# Pruv Studio
## Technical architecture

**Purpose:** Define a safe, maintainable architecture for orchestrating the official Parano1d Pruv toolchain.

**Important:** This is a proposed architecture, not a claim about the current repository. The implementation agent must inspect the actual target repository and current upstream interfaces before choosing frameworks, packages, or exact APIs.

## 1. Architecture goals

- Keep Parano1d's official compiler, verifier, CLI, node, and proof behavior authoritative.
- Separate orchestration from presentation.
- Make runs reproducible and auditable.
- Support CLI and CI use without requiring a UI.
- Isolate live tests and prevent accidental production access.
- Make upstream version changes visible.
- Avoid storing or handling wallet secrets.

## 2. High-level design

```text
Developer / CI
      |
      v
Pruv Studio CLI / Local UI
      |
      v
Application service layer
      |
      +----------------------+
      |                      |
      v                      v
Workspace & config       Run coordinator
      |                      |
      |                      v
      |                Scenario engine
      |                      |
      |          +-----------+-----------+
      |          |           |           |
      v          v           v           v
Toolchain     Pruv CLI    Z3 adapter   Parano1d test
doctor        adapter     adapter      adapters
                                  |
                                  v
                         Isolated local process
                         / fixture / loopback RPC
                                  |
                                  v
                         Result normalization
                                  |
                    +-------------+-------------+
                    |                           |
                    v                           v
               JSON report                 HTML report
```

The UI, if selected, must call the same application services as the CLI. It must not implement its own command execution or status logic.

## 3. Core modules

### 3.1 Workspace manager
Responsibilities:
- Resolve and validate a user-selected workspace.
- Identify Pruv source and parameter files.
- Establish a safe output directory.
- Reject path traversal and unsafe symlink escapes.
- Snapshot source metadata and cryptographic hashes.
- Never rewrite source files.

### 3.2 Toolchain doctor
Responsibilities:
- Detect binaries and versions.
- Run safe version/help probes.
- Check platform compatibility.
- Check Z3 availability.
- Check optional node, CLI, miner, Python, `unshare`, and fixture prerequisites.
- Distinguish required from optional dependencies.
- Return a structured capability report.

The doctor must not start a node, create a wallet, fund a contract, submit a call, mine, or mutate fixtures.

### 3.3 Process execution service
Responsibilities:
- Launch official binaries using argument arrays.
- Avoid shell-string concatenation.
- Capture stdout and stderr separately.
- Capture exit code and duration.
- Apply timeouts and termination.
- Use a restricted environment-variable allowlist.
- Redact secrets before persistence.
- Record executable path, version, and hash where practical.
- Store logs as run artifacts.

Use a platform-aware process abstraction. The exact language and library are open until the repository and target platforms are inspected.

### 3.4 Pruv adapter
Responsibilities:
- Invoke the official `pruv` commands.
- Map inputs and outputs into Pruv Studio's normalized result model.
- Preserve original output.
- Avoid duplicating compiler parsing or semantics.
- Detect tool capabilities and version.
- Keep command-specific behavior behind a versioned adapter.

Documented command family to verify against current source:
- `pruv check`
- `pruv verify`
- `pruv build`
- `pruv smt`

Do not assume flags or output formats without checking the current binary and source.

### 3.5 Z3 adapter
Responsibilities:
- Locate and validate Z3.
- Pass the executable to the official Pruv verifier through its documented option or environment.
- Capture solver output and exit status.
- Distinguish conclusive verification from timeout or tool failure.
- Never reinterpret an unknown solver response as success.

Pruv Studio must not implement a second SMT translation or a substitute solver.

### 3.6 Scenario engine
Responsibilities:
- Load versioned scenario definitions.
- Check prerequisites before execution.
- Build a dependency graph or ordered sequence of steps.
- Run steps with bounded timeouts.
- Evaluate expected outcomes.
- Stop or continue according to explicit scenario policy.
- Record artifacts and cleanup results.
- Return `Passed`, `Failed`, `Blocked`, `Skipped`, or `Not Run`.

A scenario is data plus adapters, not an arbitrary shell script stored in a UI field. If extensible scripts are later supported, they require a separate security review.

### 3.7 Parano1d integration adapter
Responsibilities:
- Use official CLI and local JSON-RPC interfaces.
- Discover contract protocol information at runtime.
- Check ABI and runtime availability before offering runtime-dependent tests.
- Use official preview and review-bound call behavior.
- Keep receipt APIs distinct from ordinary payment receipt APIs.
- Query current State separately from historical receipt verification.

Known documented RPC method family to re-verify:
- `getContractProtocol`
- `createObject`
- `getObjectStatus`
- `getObjectInstances`
- `previewObjectCall`
- `walletFundObject`
- `walletCallObject`
- `walletGetObjectOpening`
- `walletWatchObject`
- `walletListObjectStates`
- `walletListObjectReceipts`
- `exportObjectReceipt`
- `verifyObjectReceipt`
- `walletImportObjectReceipt`

All contract methods require local owner scope. Funding, preview, and call operations require an available authenticated runtime. Core JSON-RPC is HTTP; the documented default endpoint is loopback. Do not assume a WebSocket transport for core JSON-RPC.

### 3.8 Result normalizer
Responsibilities:
- Convert adapter output into stable internal result types.
- Preserve raw output.
- Attach source and parameter hashes.
- Attach toolchain version and binary identity.
- Apply status semantics consistently.
- Avoid claiming more than the test established.

### 3.9 Artifact and report service
Responsibilities:
- Write a versioned JSON report.
- Render HTML from the same normalized model.
- Save logs, generated definitions, SMT-LIB files, receipts, and scenario artifacts.
- Hash outputs.
- Redact sensitive values.
- Keep artifacts within the run directory.
- Support report generation even after a failed run.

### 3.10 UI layer (if selected)
Suggested screens:
- Workspace overview.
- Environment doctor.
- Source and parameter selection.
- Quick-check workflow.
- Scenario catalog.
- Run progress.
- Run details and logs.
- Reports and artifacts.
- Settings.

Do not commit to a frontend framework until the agent has inspected the target repository and researched accessibility, local process integration, and cross-platform packaging.

## 4. Proposed execution lifecycle

```text
Create run
   |
   v
Validate workspace and inputs
   |
   v
Probe required tools
   |
   +---- missing required dependency ----> Block run with reason
   |
   v
Snapshot source and parameters
   |
   v
Run compiler check
   |
   +---- failure ----> Record failure; stop dependent steps
   |
   v
Run Z3 verification
   |
   +---- inconclusive/error ----> Never report pass
   |
   v
Build contract definition
   |
   v
Run selected scenarios
   |
   +---- check prerequisites per scenario
   |
   +---- unavailable fixture ----> Block scenario
   |
   v
Normalize results and artifacts
   |
   v
Generate JSON and HTML reports
   |
   v
Cleanup isolated processes and temporary data
   |
   v
Finalize run status
```

The exact stop/continue policy must be configurable per suite. A failed prerequisite must block dependent steps, not the entire report-generation process.

## 5. Run directory layout

Proposed structure:

```text
.puv-studio/
  config/
    workspace.json
  runs/
    <run-id>/
      run.json
      report.json
      report.html
      logs/
        <step-id>.stdout.log
        <step-id>.stderr.log
      artifacts/
        source.snapshot
        parameters.redacted.json
        contract-definition.json
        verification.smt2
        receipts/
      tmp/
```

This is a proposal. Validate naming and whether a hidden workspace directory is appropriate. Never store private keys, master secrets, bearer tokens, or authorization capsules in the run directory.

If users select an external output path, validate it and display it before writing.

## 6. Data contracts

### Run
```json
{
  "schema_version": "1",
  "run_id": "generated-unique-id",
  "started_at": "ISO-8601 timestamp",
  "finished_at": "ISO-8601 timestamp or null",
  "workspace": {
    "display_path": "user-selected path",
    "source_sha256": "hash",
    "parameters_sha256": "hash"
  },
  "toolchain": [],
  "steps": [],
  "artifacts": [],
  "status": "Passed | Failed | Blocked | Skipped | Not Run"
}
```

This is a conceptual shape. The agent must implement a validated schema and avoid hardcoding example IDs or paths.

### Step result
```json
{
  "step_id": "stable-step-id",
  "scenario_id": "stable-scenario-id or null",
  "status": "Passed | Failed | Blocked | Skipped | Not Run",
  "started_at": "ISO-8601 timestamp",
  "duration_ms": 0,
  "exit_code": 0,
  "tool": "official tool name",
  "tool_version": "detected version",
  "command": ["executable", "argument"],
  "stdout_artifact": "artifact-id",
  "stderr_artifact": "artifact-id",
  "diagnostic_code": "classified-code or UNKNOWN",
  "summary": "human-readable result"
}
```

The command representation must redact sensitive arguments. Do not persist raw environment variables.

### Scenario definition
A scenario definition should contain:
- schema version;
- stable ID;
- title and description;
- category;
- required/optional flag;
- prerequisite predicates;
- ordered steps;
- expected exit/status rules;
- timeouts;
- artifact expectations;
- cleanup instructions;
- supported toolchain range;
- source provenance for upstream test behavior.

## 7. Scenario architecture

Separate scenario levels:

### Level 1: Local static checks
- Pruv source parsing and policy checks.
- Parameter validation.
- Native instruction/register bounds.
- Definition build.
- SMT-LIB export.

### Level 2: Formal postcondition checks
- Valid properties.
- False properties.
- Infeasible programs.
- Missing solver and timeout behavior.
- Clear statement of property scope and assumptions.

### Level 3: Local runtime integration
- Protocol discovery.
- Runtime availability.
- Create and fund in isolated local fixture.
- Valid preview and call.
- Unauthorized and invalid requests.
- Fee/payout/recipient boundaries.
- Successor and close behavior.

### Level 4: Live lifecycle and recovery
- Deadline recovery.
- Restart.
- Pruning.
- Receipt export, verification, and import.
- Fresh-node verification.
- Reorganization and canonical status where applicable.

Do not collapse these into one green "verified" badge. Display the exact level that ran.

## 8. Safety architecture

### Network
- Default network policy is offline except for loopback RPC.
- Do not permit arbitrary RPC URLs in the MVP.
- Do not bind local node RPC to public interfaces.
- Do not treat an HTTP bearer token as transport encryption.
- Live scenarios must use a loopback-only network namespace when required by upstream instructions.

### Process execution
- Use direct process APIs with argument arrays.
- Never execute untrusted command strings from scenario metadata.
- Apply timeouts.
- Terminate child processes on cancellation or parent exit.
- Record cleanup failures.
- Restrict process working directories.
- Use fresh temporary data directories.

### Secrets
- Do not request or persist user wallet master secrets.
- Use only upstream-provided isolated test keys and fixtures.
- Redact sensitive parameters and environment values.
- Never include authorization capsules or bearer tokens in reports.

### File safety
- Reject output paths outside the selected safe root unless explicitly confirmed.
- Do not overwrite user files.
- Use unique run directories.
- Do not mutate upstream source fixtures.
- Verify hashes before and after copying fixtures.

### Transaction safety
- Do not connect to mainnet for tests.
- Do not submit or mine against a production node.
- Any feature that signs or broadcasts must be excluded from the first release.
- If a future feature requires transaction authorization, it needs a separate threat model and explicit review.

## 9. Compatibility strategy

- Detect tool version and protocol ABI at runtime.
- Use an adapter per supported tool version when output or flags differ.
- Avoid hardcoded activation heights and network parameters.
- Store compatibility metadata in each report.
- Fail closed on unknown ABI or incompatible tool versions.
- Add contract tests for each supported adapter.

## 10. CI architecture

CI should call the same CLI and application service used locally.

Expected flow:
1. Checkout source.
2. Install verified prerequisites.
3. Run toolchain doctor.
4. Run quick checks.
5. Run deterministic scenarios.
6. Export JSON/HTML reports.
7. Upload reports even when tests fail.
8. Return non-zero for required failures.

Do not run complex live scenarios in public CI until fixture provisioning, resource cost, cleanup, and network isolation have been independently validated.

## 11. Architecture decisions to resolve

The implementation agent must compare:
- CLI-first versus local web UI versus desktop app.
- Rust-only versus Rust runner with a web UI.
- Direct invocation of official live scripts versus a first-party scenario adapter.
- JSON schema and report compatibility.
- Fixture storage and provisioning.
- Cross-platform process isolation.
- Whether any existing official SDK is suitable for the contract layer.
- Whether a TypeScript wrapper would add value over the Rust authorization library.
- Whether local RPC is sufficient for the first release.

Record an Architecture Decision Record for each consequential choice.

## 12. Required architecture tests

- Path validation and traversal rejection.
- Process timeout and cancellation.
- Child-process cleanup.
- Environment-variable filtering.
- Secret redaction.
- Stable status normalization.
- JSON schema validation.
- HTML escaping and local-only report behavior.
- Tool version mismatch.
- Unknown ABI handling.
- Missing fixture handling.
- No accidental external RPC.
- No overwrite of existing artifacts.
- Deterministic report content aside from expected timestamps and run IDs.
