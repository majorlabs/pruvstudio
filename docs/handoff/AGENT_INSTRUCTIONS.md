# Pruv Studio
## Instructions for the coding agent and Claude

These instructions are mandatory for the project handoff.

## 1. Mission

Build Pruv Studio, a developer testing workspace for Parano1d Pruv contracts, under the Developer Tools & Data track.

The product direction is already selected. Do not restart ideation, replace the project with another concept, or spend the implementation phase generating unrelated ideas.

Your job is to independently research, validate, design, implement, test, and document Pruv Studio.

## 2. Claude must be an author or co-author

Use Claude as an active author or co-author throughout the project.

Claude should contribute to:
- independent technical research;
- competitor and workflow analysis;
- product requirement review;
- architecture design;
- implementation planning;
- code generation and refactoring;
- test design;
- debugging;
- documentation;
- security and quality review.

Do not use Claude only to proofread a finished README. Give Claude substantive work and preserve its useful findings in the project documents or implementation.

If Claude Code or another Claude interface is unavailable in the environment, report the limitation clearly. Do not pretend Claude participated.

Use Claude Code features where appropriate:
- root `CLAUDE.md` for persistent project rules;
- focused subagents for independent research, test review, and security review;
- skills for repeatable procedures;
- hooks for deterministic checks where useful.

Do not create unnecessary agents or add workflow complexity without a clear benefit.

## 3. Read the handoff first

Before changing code, read all of these files in full:

1. `AGENT_INSTRUCTIONS.md`
2. `prj.md`
3. `prd.md`
4. `architecture.md`
5. `README.md`
6. `resources.md`

Treat these documents as the product brief and starting bibliography. Keep them synchronized as decisions change.

## 4. Independent deep research is mandatory

The research in `resources.md` is a starting point, not a limit.

Conduct your own broad and current research before finalizing architecture or implementation. Do not stop after opening the listed links.

Research at least:

### Parano1d and Pruv
- Official docs across contracts, developer workflow, testing, workspace, CLI, RPC, receipts, protocol, wallet, and architecture.
- Current main repository and source code.
- Pruv crate, examples, tests, CLI argument parsing, compiler output, and Z3 integration.
- Existing live Pruv scripts and their fixtures, environment variables, isolation, cleanup, and generated artifacts.
- Current releases, tags, commits, compatibility, and known issues.
- SDK repository, npm package, TypeScript exports, Rust authorization crate, and contract operation support.
- Existing community examples, integrations, and tools.
- Open issues, discussions, and roadmap statements relevant to developer tooling.

### Comparable products and developer experience
- Foundry, Hardhat, Anchor, and other relevant contract testing toolchains.
- Local developer environments, test orchestration, structured reports, CI integration, diagnostics, and scenario management.
- Open-source test runners and report formats that fit a local-first developer product.
- IDE integrations and language-server tools, including whether a Pruv-specific implementation already exists.

### Engineering and security
- Process orchestration and sandboxing.
- Cross-platform local execution.
- Secrets redaction.
- Report artifact security.
- JSON schema versioning.
- CLI design and CI exit-code conventions.
- License compatibility and dependency health.
- Naming conflicts for Pruv Studio.

### Research standards
- Prefer primary sources and current official documentation.
- Verify documentation claims against source code.
- Record versions, commit hashes, and access dates.
- Compare competing approaches.
- Record uncertainty and conflicting evidence.
- Distinguish facts, proposals, and assumptions.
- Do not fabricate features, commands, API methods, performance claims, test results, or compatibility.
- Do not treat search-result snippets as definitive evidence.

## 5. Repository resource restriction

Do not reference, cite, rely on, or reuse resource lists, research notes, documentation links, downloaded reference packs, or prior research files already present inside the user's target repository.

This restriction applies to repository resource files and research artifacts. It does not prevent you from inspecting the actual application source code, build files, tests, configuration, and project structure to understand the implementation.

Use the supplied `resources.md` as an initial external bibliography, then independently verify the relevant sources. Find additional external sources. Do not assume the supplied list is complete.

When documenting research:
- cite external official sources and upstream repositories;
- include the exact source URL and relevant version/commit;
- do not cite the target repository's existing resource documents;
- do not treat copied or cached documentation in the target repository as authoritative.

If the repository contains an old research file with useful leads, do not cite or reuse it. Find and verify the information independently from its original external source.

## 6. Do not narrow the research prematurely

Do not limit the investigation to:
- the exact tools named in these handoff documents;
- the exact architecture diagram;
- the first proposed UI framework;
- only CLI workflows;
- only compiler checks;
- only the current scenario list;
- only the first few competitor products.

Explore adjacent approaches and identify better options. The product identity remains Pruv Studio, but the architecture, implementation stack, and feature ordering must follow evidence.

If research finds an existing upstream or third-party tool that already solves a proposed feature, do not duplicate it blindly. Explain whether Pruv Studio should integrate it, wrap it, or leave it out.

## 7. Phase 0: establish the actual environment

Before implementation:
- identify the target repository root;
- inspect git status and current branch;
- identify existing uncommitted changes;
- inspect package manifests, lockfiles, build scripts, tests, and runtime requirements;
- identify supported operating systems;
- inspect existing application architecture;
- identify available credentials and integrations without printing secrets;
- verify the exact installed toolchain.

Do not overwrite existing work. Do not assume the repository is empty. Do not rename or delete files without a clear reason and explicit approval where destructive.

Produce a short environment report with:
- repository and branch;
- current status;
- language and framework;
- build/test commands;
- existing relevant modules;
- detected tool versions;
- blockers;
- conflicts between current repository state and the handoff.

## 8. Phase 1: independent research report

Before selecting implementation details, produce a research report containing:

1. Current Pruv workflow.
2. Existing upstream tools and test layers.
3. Exact compiler command behavior.
4. Exact Z3 integration and error behavior.
5. Live test prerequisites and isolation requirements.
6. RPC and contract-call workflow.
7. Receipt semantics and limitations.
8. SDK capabilities and gaps.
9. Comparable developer-tool workflows.
10. Existing overlap and duplicate-feature risks.
11. Security and platform risks.
12. Recommended MVP architecture.
13. Alternatives considered and rejected.
14. Unresolved questions.

Use external source citations. Include dates, versions, and commit identifiers where possible.

## 9. Phase 2: reconcile requirements and architecture

Review the research against `prj.md`, `prd.md`, and `architecture.md`.

Update the documents where the evidence requires changes. Preserve the selected product and central purpose.

Create Architecture Decision Records for major choices, including:
- CLI-first, local web UI, or desktop application;
- runtime and language choices;
- process execution approach;
- scenario format;
- fixture strategy;
- report schema;
- CI integration;
- persistence model;
- security boundaries.

Do not choose a framework because it is fashionable. Compare fit, maturity, maintenance, platform support, dependency cost, and implementation effort.

## 10. Phase 3: prove the upstream workflow before building wrappers

Manually validate the official workflow in a safe environment.

At minimum:
- locate or build the official Pruv compiler;
- run a known valid `check`;
- run a known valid `verify`;
- run a deliberately false property and confirm it does not pass;
- run `build` and validate the generated definition;
- inspect `smt` output and Z3 behavior;
- inspect actual CLI output and exit codes;
- confirm what is machine-readable and what requires parsing;
- inspect one upstream scenario's prerequisites and cleanup without using production data.

Do not report a test as passed unless it ran successfully in the actual environment.

If the live fixture is unavailable, record the blocker and continue with safe compiler/verifier tests. Do not fabricate a fixture or a live result.

## 11. Phase 4: implementation order

Use this order unless research provides a documented reason to change it:

### Milestone A: foundation
- project structure;
- configuration;
- workspace validation;
- structured logging;
- result/status model;
- toolchain doctor;
- process execution service.

### Milestone B: official compiler workflow
- Pruv adapter;
- `check`;
- `verify`;
- `build`;
- optional `smt` export;
- robust output capture;
- input/output hashing.

### Milestone C: scenario engine
- versioned scenario definitions;
- prerequisite checks;
- ordered steps;
- timeouts;
- cleanup;
- positive and negative tests;
- honest blocked/skipped states.

### Milestone D: reporting
- JSON schema;
- HTML report;
- artifact registry;
- secret redaction;
- run history or local run listing.

### Milestone E: CLI and CI
- non-interactive commands;
- documented exit codes;
- CI workflow example;
- artifact publishing.

### Milestone F: UI
Build a UI only after the runner is reliable and the architecture decision supports it. Reuse the same services and status model.

Do not spend time on decorative UI while compiler checks and reports are still unreliable.

## 12. Required scenario coverage

Inspect upstream tests and map existing coverage before implementing anything new.

The initial scenario catalog should investigate:
- valid Pruv budget source;
- invalid syntax or parameters;
- instruction/register limit violations;
- valid Z3 postcondition;
- false postcondition;
- infeasible program;
- Z3 missing, error, and timeout;
- arithmetic overflow/underflow;
- wrong authority;
- wrong slot or creation ID;
- payout ceiling;
- recipient mismatch;
- fee ceiling;
- early close;
- stale review;
- valid payout and successor;
- deadline recovery;
- receipt export and verification;
- receipt verification after pruning and restart.

For each case, record whether it is already covered by upstream tests. Prefer wrapping upstream tests where safe and stable. Add new tests only where Pruv Studio needs to verify its own orchestration, status mapping, report output, or missing workflow coverage.

## 13. Critical technical rules

### Official toolchain
- Do not reimplement Pruv parsing, code generation, native semantics, Z3 translation, proof verification, or consensus logic.
- Invoke the official compiler and tools.
- Do not patch upstream Parano1d code merely to make the demo easier.
- Do not assume a high-level TypeScript contract client exists. Inspect actual exports.
- Do not invent RPC methods or CLI flags.

### Contract execution
- Check protocol and runtime availability before runtime-dependent actions.
- All contract methods require the documented local owner scope.
- Preserve review binding for transaction ID, call height, authority, and recovery context.
- A changed review requires a fresh preview.
- Submission is not confirmation.
- Use contract receipt verification/import methods for contract receipts.
- Query current State separately when reporting current spendability.

### Test isolation
- Never point the default runner at mainnet.
- Never use production wallet files or keys.
- Use fresh data directories.
- Do not mutate source fixtures.
- Use loopback-only networking for live scenarios that require it.
- Do not execute a live scenario until its fixture and cleanup requirements are understood.
- Do not treat a development binary as a production proof test.

### Process execution
- Use argument arrays.
- Never build shell commands by concatenating user input.
- Apply timeouts and process cleanup.
- Restrict environment variables.
- Redact sensitive values.
- Record exact executable versions and outputs.
- Reject unsafe paths and overwrites.

### Reporting
- Never fabricate test output.
- Never hardcode success data.
- Never convert missing prerequisites into a pass.
- Preserve raw logs.
- Use a versioned JSON schema.
- Generate reports for failed runs too.

## 14. Claude collaboration protocol

Use Claude as a genuine co-author and reviewer.

Suggested delegation:
- Research agent: official Parano1d/Pruv source and workflow.
- Ecosystem agent: Foundry, Hardhat, Anchor, and comparable testing UX.
- Security agent: process execution, local RPC, secrets, filesystem, report safety.
- Test agent: scenario matrix, fixture requirements, acceptance tests.
- Claude lead: reconcile findings, author architecture and implementation plan, implement or review core modules.

Claude should cross-check other agents' findings. Do not accept unverified agent summaries. Keep a source register and distinguish confirmed facts from assumptions.

Before a major merge, ask Claude to review:
- architecture consistency;
- requirements coverage;
- process and filesystem safety;
- test coverage;
- failure/status semantics;
- dependency and license choices.

## 15. Quality gates

Before calling a milestone complete:
- run formatting and lint checks;
- run relevant unit tests;
- run integration tests with isolated fixtures;
- validate JSON schema;
- test report generation after failure;
- test missing dependency behavior;
- test timeouts and cancellation;
- test secret redaction;
- test path traversal and overwrite protection;
- inspect git diff;
- update documentation;
- ask Claude to review the diff.

Do not claim success if a command was not run. Record the exact command and result.

## 16. Demo requirements

The demo must use real Pruv source and actual official tools.

Show:
1. workspace and toolchain readiness;
2. a valid source passing the official compiler;
3. a meaningful failing case, such as a false postcondition or invalid policy;
4. the reason for failure;
5. a scenario run with explicit statuses;
6. a generated report with source/toolchain evidence.

If the live node fixture is unavailable, do not fake a live lifecycle test. Explain the blocked prerequisite and demonstrate the working compiler/verifier/report workflow.

## 17. Completion report

At the end, provide:
- implemented features;
- architecture decisions;
- files created or changed;
- exact setup and run commands;
- tests actually executed and results;
- tests blocked and why;
- security controls implemented;
- known limitations;
- remaining work;
- links to reports or demo artifacts;
- confirmation of Claude's substantive contributions.

Do not claim the project is complete while required acceptance criteria remain untested.
