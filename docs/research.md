# Research report

Accessed 24 December 2026. Unless noted, upstream facts come from reading or
running [Parano1d](https://github.com/ignotusnemo/parano1d) at commit
`6a483f5d9510a7cceec9dbc9df73793f5eda38d2` (9 December 2026, workspace 2.1.1,
`pruv` 0.1.0). "Ran" means the behaviour was observed here with Z3 5.5.0.

## 1. Current Pruv workflow

Write a `.pruv` source and a JSON object of parameters, then use four commands:
`check`, `verify`, `build`, `smt`. The compiler targets the existing contract
ABI 3: 16 instructions, two persistent `u64` registers, two scratch registers.
Source: [language guide](https://docs.parano1d.org/contracts/pruv).

`pruv` must be built from source. The 2.1.0 Core archive has the node, CLI and
miner but not the compiler.

## 2. Upstream tools and test layers

The [testing guide](https://docs.parano1d.org/developers/testing) describes
crate tests, cross-crate release tests, Z3 tests behind `--include-ignored`, and
Python scripts driving fresh processes. They already cover the native rules
well, so Pruv Studio runs selected ones by name instead of copying them. See
[scenarios.md](scenarios.md).

## 3. Compiler behaviour

Ran, using upstream's examples and our own fixtures:

| Case | Exit | Output |
| --- | --- | --- |
| `check`, valid | 0 | `SpendingBudget: ABI 3, 3/16 instructions, 2/2 state registers, 2 postconditions` |
| `verify`, valid | 0 | `… 2 postconditions verified for every successful ABI 3 integer execution` |
| `build` or `smt` with `--out` | 0 | Nothing printed |
| Any rejection | 1 | One `pruv: …` line on stderr |
| Output path exists | 1 | `File exists (os error 17)`, file untouched |
| Unknown subcommand | 2 | Usage text |

There is **no machine-readable output**. Diagnostics are classified from message
prefixes recorded from the real binary, with the raw text kept. Unfamiliar text
is `UNKNOWN`, and never a pass.

## 4. Z3 integration

`noid_pruv/src/verify.rs` starts Z3 with `-in -smt2`, sets a 10 second query
timeout, adds a wall-clock limit, and expects exactly `sat` (some call can
succeed) then `unsat` (none breaks a postcondition). The initial state is
universally quantified, so a proof covers one call from *any* state.

Ran: counterexample, infeasible program, missing solver, solver error and
`unknown` all exit 1 with distinct messages. An `unknown` answer does not say
whether it was a timeout, so it is reported as `Z3_INCONCLUSIVE`; `Z3_TIMEOUT`
is used only for the wall-clock message. The counterexample's values are not
printed. A source with no `ensures` is refused by `verify`.

## 5. Live test prerequisites

`scripts/live_pruv_contract_scenario.py` and `live_pruv_cli_scenario.py` need
Linux `unshare` for a loopback-only network namespace; `ip`, `fuser` and
`taskset`; 12 CPUs, because processes are pinned to CPUs 0 to 11; an isolated node with a matching proof bank; CLI and miner from the
same source version; Z3; and a fresh output directory. The first starts from a stopped,
*passed* fixture with `branch-a` and `branch-b` (`NOID_PRUV_SOURCE_FIXTURE`), the
second from the first one's output (`NOID_PRUV_CLI_SOURCE`). No download for the
fixture was found. Neither script was run.

## 6. RPC and contract calls

From `docs/contracts/api.md`. Contract methods need local owner scope. Funding,
previews and calls also need `runtime_available = true`. A call is previewed,
then submitted with `expected_txid`, `expected_call_height`,
`expected_authority` and `expected_recovery` from that preview. Submission is
not confirmation. Pruv Studio makes no RPC calls.

## 7. Receipts

From `docs/contracts/receipts-and-recovery.md`. A contract receipt proves a past
call and survives pruning of the original block. It is a different format from
an ordinary payment receipt, with its own methods, and does not show that the
output is still unspent. That needs a separate query of current State.

## 8. SDK

[`@parano1d/sdk`](https://github.com/ignotusnemo/parano1d-sdk) 0.1.1 (commit
`6ecef54dc40a7eed96be1a5481ed744592928b60`) exports amounts, types, RPC, native
and catalog modules. It has no high-level Pruv test client. The Rust
`parano1d-authorization` crate supports ABI 3 operations, but it authorizes
calls, which is outside this release.

## 9. Comparable tools

| Tool | Observed | Used here |
| --- | --- | --- |
| [Foundry](https://github.com/foundry-rs/foundry) | CLI first; `forge test` can write JUnit XML (`crates/forge/src/cmd/test/mod.rs`) | CLI first, results for CI |
| [Hardhat](https://hardhat.org/docs/guides/testing) | Separates fast Solidity unit and fuzz tests from TypeScript integration tests | Separate evidence layers |
| [Anchor](https://www.anchor-lang.com/docs/references/cli) | One `anchor test` command that also manages a validator | One `run` command; no node management yet |

[SARIF 2.1.0](https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html),
[CTRF](https://ctrf.io/) and JUnit were considered as report formats. None has a
natural place for blocked prerequisites, solver evidence and input hashes
together, so the report has its own schema. A JUnit export could be added.

## 10. Overlap

From the published entries of all 71 projects on
[every track](https://hackathon.parano1d.org/projects), as their teams describe
them. The 20 Tools & Data entries, Clause and Testbed1d were read closely; the
other tracks were searched for Pruv and testing terms. No code was reviewed.

| Project | Shared with Pruv Studio | Different |
| --- | --- | --- |
| **Clause** (Tools & Data, prototype) | Runs the real `pruv` and Z3; 30 lifecycle scenarios | A browser editor with a debugger and decompiler. No command line, CI or saved run evidence mentioned |
| **Testbed1d** (Infrastructure, prototype) | Plans scenario files and a CLI runner with JSON/JUnit reports for CI | A local chain that executes contracts and apps. No Pruv checking or Z3 verification mentioned |
| **Doomsday DevKit** (Tools & Data, prototype) | CLI, CI gate, reports | Tests whether an app survives chain faults |
| **PruvGuard** (Tools & Data, idea) | Plans a CLI with exit codes for CI | Its own analysis of one property: payments cannot exceed a cap |

So neither running the official tools nor scenarios with CI reports is unique.
The combination not found elsewhere is: check, verify and build one contract with
the official tools, run Parano1d's own native tests alongside, and keep evidence
(input hashes, tool versions, raw logs, honest Blocked states) others can repeat.

Consequences: do not build a contract editor or debugger (Clause) or a local
chain (Testbed1d). A visual interface should show runs and reports.

Searches of GitHub, npm and crates.io found nothing named Pruv Studio, and no
Pruv language server or VS Code extension. No trademark search was done.

Upstream's issue list had 16 issues, read by title: two open, on a name registry
and CPU features. None mentions Pruv or developer tooling.

## 11. Security and platform risks

| Risk | Response |
| --- | --- |
| An untrusted workspace chooses what runs | Tools come from flags, environment or absolute `PATH` entries, never from workspace files |
| Scenario files as a way to run commands | Scenarios name adapters and inputs only |
| Secrets in reports | Unexpected parameter values, bearer tokens and local paths are redacted; children get an environment allowlist |
| Hostile text in reports | HTML is escaped, has no scripts, and carries a restrictive content security policy |
| Hung or orphaned processes | Timeouts and cancellation kill the whole process group |
| Upstream wording changes | Version and ABI are checked first; unqualified versions are blocked unless allowed |
| Upstream tests are third-party code | Opt-in, from an unmodified checkout at a known commit, offline |

## 12. Recommended MVP

A Rust CLI running the official binaries, with JSON scenarios, a versioned JSON
report and a static HTML view. See [decisions.md](decisions.md).

## 13. Rejected alternatives

- Linking the upstream crates: ties the build to their internals, and reports
  would no longer describe the tool developers actually use.
- Our own SMT encoding for multi-call properties: a second translation could
  disagree with the official one. The brief forbids it.
- Starting with a web or desktop interface, before the runner was proven.

## 14. Unresolved

- How to obtain or build the live qualification fixture.
- Which Z3 versions upstream supports. No range is documented; 5.5.0 was tested.
- Whether upstream would accept machine-readable diagnostics.
- Name clearance, and the project licence.
