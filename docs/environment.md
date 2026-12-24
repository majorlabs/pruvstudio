# Environment report

Taken 24 December 2026, before implementation.

| Item | Finding |
| --- | --- |
| Repository | `majorlabs/pruvstudio`, public, default branch `main`, no commits or files |
| Branch | `claude/relaxed-brown-5efev3` |
| Language, build, tests, modules | None existed |
| Machine | Ubuntu 24.04, x86-64, 4 cores (cloud container) |
| Rust | 1.97.0; the Parano1d checkout pins and uses 1.96.0 |
| Z3 | Not installed at first; 5.5.0 installed from PyPI (`z3-solver`) |
| Pruv | `pruv` 0.1.0, built from Parano1d `6a483f5d9510a7cceec9dbc9df73793f5eda38d2` |
| Python, `unshare` | 3.13.18; util-linux 2.39.3 |
| Credentials | None are needed or read |

**Blockers.** There is no stopped qualification fixture, isolated node with a
matching proof bank, `parano1d-cli` or `parano1d-miner`. The live scenarios
could not be run.

**Conflicts with the brief.** None in the repository, which was empty. The brief
suggests `.puv-studio/` for state; this uses `.pruvstudio/`.
