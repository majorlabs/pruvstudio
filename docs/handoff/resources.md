# Pruv Studio
## Research notes and external resources

**Research snapshot:** 24 December 2026  
**Purpose:** Starting bibliography for the implementation agent. This list is not exhaustive. The agent must conduct its own current research and verify each relevant claim against official sources and upstream code.

## 1. Parano1d official documentation

### Pruv language and compiler
- Pruv language guide: https://docs.parano1d.org/contracts/pruv
- Upstream Pruv documentation source: https://github.com/ignotusnemo/parano1d/blob/main/docs/contracts/pruv.md
- Contract integer core and ABI: https://docs.parano1d.org/contracts/core
- Contract templates: https://docs.parano1d.org/contracts/templates
- Contract overview: https://docs.parano1d.org/contracts

Research findings:
- Pruv compiles source into the existing ABI 3 contract format.
- The documented native program limit is 16 instructions, two persistent `u64` registers, and two scratch registers.
- The documented compiler workflow includes `check`, `verify`, `build`, and `smt`.
- `check` validates syntax, types, policy fields, and native resource limits.
- `verify` checks declared postconditions using local Z3.
- The documented grammar excludes functions, loops, and cross-contract calls.
- Source and expression limits are bounded. Re-check exact limits in current source before surfacing them in the UI.

### Testing and development workflow
- Developer testing guide: https://docs.parano1d.org/developers/testing
- Upstream testing documentation: https://github.com/ignotusnemo/parano1d/blob/main/docs/developers/testing.md
- Workspace map: https://docs.parano1d.org/developers/workspace
- Build from source: https://docs.parano1d.org/developers/build
- JSON-RPC reference: https://docs.parano1d.org/reference/rpc

Research findings:
- Upstream describes crate-level invariants, cross-crate release tests, and fresh-process live scenarios.
- Pruv tests include source/native differential tests, u64 boundary cases, parser/resource-limit checks, and Z3 tests for valid properties, counterexamples, and infeasible programs.
- Live Pruv scenarios cover compilation, real RPC creation/funding, native opcodes, unauthorized calls, deadline recovery, pruning, restart, and fresh-node receipt verification.
- The live scripts require isolated fixtures, matching node/CLI/miner/compiler versions, Z3, fresh output directories, and loopback-only network namespaces.
- Some scripts write reports, logs, hashes, definitions, and receipts. The agent must inspect cleanup and fixture requirements before running them.

### Contract API and lifecycle
- Contract API: https://docs.parano1d.org/contracts/api
- Contract lifecycle: https://docs.parano1d.org/contracts/lifecycle
- Receipts and recovery: https://docs.parano1d.org/contracts/receipts-and-recovery
- Receipt concepts: https://docs.parano1d.org/concepts/receipts
- Proof-native contracts: https://docs.parano1d.org/concepts/proof-native-contracts
- Networking: https://docs.parano1d.org/architecture/networking

Research findings:
- Contract API methods use the local JSON-RPC endpoint and the `paranoid_` prefix.
- Contract methods require local owner scope.
- Funding, previews, and calls require `runtime_available = true`.
- The API exposes protocol discovery, creation, status, instance listing, preview, funding, calls, watch/list operations, receipt export, receipt verification, and receipt import.
- Contract calls use review-binding fields including expected transaction ID, call height, authority, and recovery context.
- A successful submission is not the same as block confirmation.
- Contract receipts must use contract-specific receipt methods. Ordinary payment receipt verification is a different format.
- Receipt verification establishes evidence for a past call. It does not prove the resulting output remains unspent. Current State must be queried separately.
- Exported contract receipts remain verifiable after the original block body is pruned, subject to the documented evidence and canonical-chain checks.

### Wallet and native finance
- Wallet guide: https://docs.parano1d.org/wallet
- Token, trading, and NFT walkthrough: https://docs.parano1d.org/wallet/defi-walkthrough
- Native finance: https://docs.parano1d.org/contracts/native-finance

These pages help distinguish the existing wallet/native finance feature set from the Pruv Studio scope. Pruv Studio should not rebuild the native NFT marketplace, DEX, token tools, or wallet UI.

## 2. Parano1d source repositories

- Main Parano1d repository: https://github.com/ignotusnemo/parano1d
- Pruv source directory: https://github.com/ignotusnemo/parano1d/tree/main/noid_pruv
- Pruv examples: https://github.com/ignotusnemo/parano1d/tree/main/noid_pruv/examples
- Pruv tests: https://github.com/ignotusnemo/parano1d/tree/main/noid_pruv
- Live Pruv contract scenario: https://github.com/ignotusnemo/parano1d/blob/main/scripts/live_pruv_contract_scenario.py
- Live Pruv CLI scenario: https://github.com/ignotusnemo/parano1d/blob/main/scripts/live_pruv_cli_scenario.py
- SDK repository: https://github.com/ignotusnemo/parano1d-sdk

The implementation agent must inspect current source, manifests, CLI argument definitions, test helpers, and script headers. Do not assume a path or command remains unchanged.

## 3. Parano1d SDK

- npm package: https://www.npmjs.com/package/@parano1d/sdk
- SDK repository: https://github.com/ignotusnemo/parano1d-sdk

Research findings:
- The published TypeScript SDK describes typed integration for native tokens, launchpad, DEX, and NFTs.
- Its README documents `JsonRpcTransport`, `NativeClient`, exact decimal amount helpers, native intent preparation, and state-change handling.
- The SDK also documents Rust authorization support for ABI 3 contract operations and Pruv output.
- Do not assume the TypeScript package exports a complete high-level Pruv contract test client. Inspect the actual package exports and source before choosing it.
- The Rust authorization library's `Operation` API is documented as supporting ABI 3 contract openings, controller selection, call height, and native policy preflight. Verify current signatures and crate version.

## 4. Comparable developer tools

These are product-design references, not dependencies or direct implementation templates.

### Foundry
- Official site and documentation: https://getfoundry.sh/
- Repository: https://github.com/foundry-rs/foundry
- Foundry book: https://book.getfoundry.sh/

Useful patterns:
- One coherent toolchain with distinct build, test, debug, and interaction tools.
- CLI-first workflow.
- Fuzz and invariant testing as first-class test categories.
- Local development node and utilities.
- Fast feedback and clear test output.

Pruv Studio should not copy EVM-specific behavior or imply Pruv supports EVM fuzzing or Anvil.

### Hardhat
- Testing overview: https://hardhat.org/docs/guides/testing
- Coverage: https://hardhat.org/docs/tutorial/coverage
- Getting started: https://hardhat.org/docs/getting-started
- Configuration: https://hardhat.org/docs/reference/configuration

Useful patterns:
- Separate focused contract tests from higher-level TypeScript integration tests.
- Test flows that mirror how application consumers use contracts.
- Clear traces, diagnostics, and coverage reports.
- A configurable local simulation environment.

Do not claim Parano1d has an EVM or supports Hardhat's runtime.

### Anchor
- Local development: https://www.anchor-lang.com/docs/quickstart/local
- Anchor configuration: https://www.anchor-lang.com/docs/references/anchor-toml
- LiteSVM: https://www.anchor-lang.com/docs/testing/litesvm
- Mollusk: https://www.anchor-lang.com/docs/testing/mollusk

Useful patterns:
- A predictable project structure.
- A standard `anchor test` entry point.
- A choice between in-process tests and local-validator tests.
- Generated typed client artifacts.
- Clear test setup and environment configuration.

Do not assume Anchor's local validator or IDL model maps to Parano1d.

## 5. Claude Code documentation

- How Claude Code works: https://code.claude.com/docs/en/how-claude-code-works
- Subagents: https://code.claude.com/docs/en/sub-agents
- Extend Claude Code: https://code.claude.com/docs/en/features-overview
- Steering Claude Code: https://claude.com/resources/articles/steering-claude-code-skills-hooks-rules-subagents-and-more

Useful patterns:
- Claude Code gathers context, takes action, and verifies results.
- `CLAUDE.md` holds persistent project instructions.
- Subagents can perform isolated research and code review.
- Skills can hold reusable procedures.
- Hooks can enforce deterministic checks.
- The agent should use Claude as an active author/co-author for research, documentation, architecture review, and implementation review, not merely mention Claude in the README.

## 6. Research gaps the coding agent must close

The sources above do not settle every implementation question. The agent must independently investigate:

1. Current Parano1d release and Pruv compiler version.
2. Exact command-line flags and output behavior for all compiler commands.
3. Whether the compiler supports stable JSON output or machine-readable diagnostics.
4. The official Z3 version range and supported install paths.
5. Whether live scenario scripts can be invoked safely as subprocesses from another application.
6. Fixture acquisition, generation, retention, and cleanup rules.
7. Cross-platform availability of `unshare` and equivalent isolation.
8. Current CLI and RPC compatibility guarantees.
9. Current TypeScript and Rust SDK exports, types, and version compatibility.
10. Whether existing community tools, IDE plugins, or upstream plans overlap with Pruv Studio.
11. Existing test report formats and CI conventions in adjacent ecosystems.
12. Security risks of local process orchestration and report artifact handling.
13. Project naming conflicts and package availability.
14. Dependency licenses and distribution constraints.
15. Whether a UI is worth building before the runner is proven.

## 7. Source quality rules

- Prefer official Parano1d docs and upstream source for protocol and tool behavior.
- Prefer official Z3 documentation for solver behavior and installation.
- Prefer official framework documentation for framework behavior.
- Use GitHub issues and discussions as leads, not as proof of current behavior.
- Record access date, version, commit, or release when available.
- Cross-check docs against source if they disagree.
- Record disagreements explicitly.
- Do not turn a search snippet into a technical guarantee.
- Do not use this list as the full research boundary. Search for additional primary sources and competing approaches.

## 8. Initial research conclusion

The strongest product opportunity is a focused orchestration and reporting layer around tools that already exist. Upstream already has a meaningful testing foundation. Pruv Studio must add value by making the workflow easier to discover, configure, run, diagnose, reproduce, and integrate into CI.

A generic compiler, generic contract SDK, generic explorer, or duplicate proof verifier is outside the intended product direction.
