# Decisions

Architecture decision records, all accepted 24 December 2026. Evidence is in
[research.md](research.md).

## 1. CLI first, with a static HTML report

CI and local use need the same non-interactive entry point, and the brief puts a
UI after a reliable runner. The HTML report already covers reading and sharing
results. **Rejected for now:** local web UI, desktop shell. A UI would call
`Runner` in `src/runner.rs`, not reimplement it.

## 2. Rust, without upstream crates

Pruv users already need Rust to build the compiler, and a single binary is easy
to install. Process groups and signals are well supported. **Rejected:**
TypeScript and Python, which add a runtime; linking `noid_pruv`, for the reasons
in the research.

## 3. Direct processes, killed as a group

Programs start from argument arrays with an environment allowlist, a fixed
working directory, capped output and a timeout. Each gets its own process group,
so its children stop too. **Cost:** Unix only for now.

## 4. Scenarios are strict JSON data

A step names an adapter (`pruv`, `upstream_test`, `live_script`) and its inputs.
Unknown fields are errors, and an expected rejection must name its diagnostic,
so a contract failing for the wrong reason fails the scenario. **Rejected:**
shell steps and plugins, which need their own security review.

## 5. Small fixtures of our own, upstream tests by name

Compiler scenarios use contracts written for this project and embedded in the
binary. Native rules are tested by running upstream's own tests. Because Cargo
succeeds when a filter matches nothing, a pass needs the line `test NAME ... ok`.

## 6. Live scenarios are detected, not run

They stay `Blocked`, listing what is missing, even if every prerequisite exists.
The scripts mine and submit transactions, and could not be tried here.
**Revisit** once a fixture is available and cleanup has been checked.

## 7. Our own versioned report schema

`report.json` follows [report.schema.json](report.schema.json), and HTML is
rendered from the same data. Tests validate real reports against it. Only
required steps decide the overall status. If every step is optional, those steps
decide, so an all-blocked suite is never green.

## 8. Plain files, never overwritten

Each run is a new directory in `.pruvstudio/runs/`, which ignores itself in Git.
There is no database, and nothing is pruned automatically.

## 9. Fail closed on versions

Only `pruv` 0.1.0 with ABI 3 and the recorded upstream commit are qualified.
Others are blocked. `--allow-unqualified` admits another version, and the report
says so, but never another ABI.

## 10. Security boundary

Pruv Studio trusts the tools and checkout you choose, and does not sandbox them.
It does not trust the workspace: inputs must resolve inside it, including through
symlinks, and it cannot select programs. There are no wallets, keys, RPC,
signing or mainnet access.

## 11. CI builds the pinned compiler

There is no official `pruv` binary to download, so CI builds and caches it by
commit. Reports are uploaded with `if: always()`. Live scenarios never run in CI.

## 12. The screen is a local page over the same runner

`pruvstudio ui` serves one page on 127.0.0.1 and calls the same `Runner` as the
command line, so there is one source of statuses and one report format. This was
postponed in decision 1 until the runner worked. It shows runs and reports. It is
not an editor or a debugger.

- Plain HTML, CSS and JavaScript compiled into the binary: no second build system
  and no network requests. **Rejected:** a frontend framework, a desktop shell.
- Any website open in the same browser can send requests to a local port. Every
  API call therefore needs a random key from the printed link, sent in a header,
  and the Host header must be local. The key is in the URL fragment, which
  browsers do not send.
- The page sends file names and scenario IDs, never commands. Contract text, logs
  and reports are inserted as text, and a content security policy blocks anything
  else. Only the files a report lists can be downloaded.
- One run at a time.

## Dependencies

Every runtime dependency offers MIT, Apache-2.0 or both, or is Unlicense/MIT
(`cargo tree -e normal -f '{p} {l}'`). `unicode-ident` also includes data under
Unicode-3.0. The project's own licence is the owner's choice.
