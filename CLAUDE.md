# Pruv Studio

A CLI and local screen (`pruvstudio ui`: `src/server.rs`, `ui/`) that run the
official Parano1d Pruv tools and record evidence. Brief and
requirements: `docs/handoff/` (`AGENT_INSTRUCTIONS.md` is binding).

## The product, in one line

One place for developers to check, test and build their Pruv contracts, with a
clear report of what passed and what failed.

The problem it solves is scattered tools and unclear failures (`prj.md`, section
2). It is not a money-safety, wallet or audit product. Before writing a README,
pitch, form answer or feature, check it against `prj.md` and `prd.md`. Write in
plain, short sentences a newcomer can follow.

## Rules

- The official tools are authoritative. Never reimplement Pruv parsing, code
  generation, native semantics, SMT translation, proofs or consensus. Never
  patch upstream, and never invent commands, flags or RPC methods.
- Nothing becomes `Passed` without evidence: exit code 0 and the recognised
  result line. Missing prerequisites are `Blocked`. Unclear output is `Failed`
  with `UNKNOWN`.
- Scenarios are data. No command strings from files or users; use argument arrays.
- No wallets, keys, signing, broadcasting, mainnet or non-loopback RPC.
- Everything persisted goes through `Redactor`. Runs are append-only: write with
  `write_new`, never overwrite.
- Test compiler wording in `src/pruv.rs` against recorded real output, and update
  `docs/research.md` when the qualified version in `src/toolchain.rs` changes.
- A report field change means updating `docs/report.schema.json`; a breaking one
  bumps `REPORT_SCHEMA`.
- The screen goes through `Runner` and decides no status itself. Insert data as
  text, never HTML. Do not build an editor, debugger or local chain.
- Do not add a LICENSE file. The owner has not chosen one.

## Checks

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test -- --include-ignored     # needs PRUVSTUDIO_PRUV and Z3

`cargo test` alone skips the tests that need the real tools and says so.
