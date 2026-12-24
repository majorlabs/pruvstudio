# Pruv Studio

**One place for developers to check, test and build their Pruv contracts, with a
clear report of what passed and what failed.**

Testing a Pruv contract today means running several separate tools, setting each
one up, and working out why a step failed. Pruv Studio runs the official
[Parano1d](https://docs.parano1d.org/contracts/pruv) tools for you in one
workflow, on your machine or in CI. It tells you what is missing, what failed and
why, and saves a report others can check and repeat.

[![ci](https://github.com/majorlabs/pruvstudio/actions/workflows/ci.yml/badge.svg)](https://github.com/majorlabs/pruvstudio/actions/workflows/ci.yml)

![A report in Pruv Studio: Check passed, Verify failed](docs/screen.png)

Use it in your browser with `pruvstudio ui`, or in a terminal:

```
$ pruvstudio run false_property.pruv --params params.json
  ✓ Passed   Source and parameter files
  ✓ Passed   Compiler check
  ✗ Failed   Postcondition verification
             postcondition violated by a successful integer execution
             Hint: Some successful call breaks an `ensures`. …
  ✓ Passed   Contract definition build
  ✓ Passed   SMT-LIB export
  ✓ Passed   Inputs unchanged during the run

✗ Failed
JSON report: …/.pruvstudio/runs/20261224T175815Z-6a89/report.json
HTML report: …/.pruvstudio/runs/20261224T175815Z-6a89/report.html
```

It does not replace the compiler, Z3, a node or a wallet. It never signs,
broadcasts, or asks for keys. A passing report is not a security audit.

## Set up

Tested on Linux x86-64. macOS should work for everything except upstream live
scenarios, but has not been tested. Windows is not supported yet.

1. Install Rust with [rustup](https://rustup.rs), and Z3 from your package
   manager, [its releases](https://github.com/Z3Prover/z3/releases), or
   `pip install z3-solver`.
2. Build the official compiler. It is not in the Parano1d release archives.

   ```sh
   git clone https://github.com/ignotusnemo/parano1d
   cd parano1d
   git checkout 6a483f5d9510a7cceec9dbc9df73793f5eda38d2
   cargo build --release --locked -p noid_pruv
   export PRUVSTUDIO_PRUV="$PWD/target/release/pruv"
   ```

3. Install Pruv Studio and check the setup.

   ```sh
   cargo install --locked --git https://github.com/majorlabs/pruvstudio
   pruvstudio doctor
   ```

## Try it

From a clone of this repository:

```sh
pruvstudio --workspace scenarios run fixtures/spending_cap.pruv --params fixtures/params.json
pruvstudio --workspace scenarios run fixtures/false_property.pruv --params fixtures/params.json
pruvstudio --workspace scenarios scenario run
```

The first passes, the second fails with exit code 1, and the third runs the 14
core scenarios. Open the printed HTML report in a browser.

To do the same on screen:

```sh
pruvstudio --workspace scenarios ui
```

Open the link it prints. Pick a contract and its settings, press **Run checks**,
and read the report. The page is served from your computer only and works
offline. The link holds a one-time key, so do not share it. Press Ctrl+C to stop.

## Commands

| Command | What it does |
| --- | --- |
| `doctor` | Show which tools are ready and how to get the rest |
| `ui` | Open the visual workspace in your browser; `--port` to choose the port |
| `check SOURCE` | Compiler check |
| `verify SOURCE` | Check, then verify postconditions with Z3 |
| `build SOURCE` | Check, then build the contract definition |
| `run SOURCE` | All of the above, plus the SMT-LIB query |
| `scenario list`, `scenario run [ID…]` | Test scenarios; `--suite core\|upstream\|live\|all`, `--file` for your own |
| `runs`, `export RUN_ID --to DIR` | Earlier reports |

Pass parameters with `--params FILE`. `pruvstudio --help` lists the options,
including `--workspace`, `--timeout` and `--json`.

| Exit code | Meaning |
| --- | --- |
| 0 | Every required step passed |
| 1 | A required step failed |
| 2 | The command was wrong; nothing ran |
| 3 | Blocked: something needed is missing or unsupported |

## Results

| Status | Meaning |
| --- | --- |
| Passed | Ran and met its expectation |
| Failed | Ran and did not |
| Blocked | Could not run; the report says what is missing |
| Skipped | Deliberately left out, with the reason |
| Not Run | An earlier step stopped the sequence |

The report keeps four kinds of evidence apart:

- **Static check**: the official compiler accepted the source and parameters.
- **Z3 postcondition check**: each declared `ensures` holds for one successful
  call from *any* incoming state. That does not by itself bound every reachable
  state; the initial state and inductive preservation need their own argument.
- **Upstream native test**: one of Parano1d's own tests passed. It covers the
  native rules, not your contract.
- **Live lifecycle scenario**: a real isolated node ran. This release reports
  what is missing for these and never runs them.

Each run gets a new directory under `.pruvstudio/runs/` holding `report.json`
([schema](docs/report.schema.json)), `report.html`, raw logs, the source
snapshot, the definition and the SMT-LIB query. Unexpected parameter values,
bearer tokens and your home and workspace paths are redacted. Contract terms and
addresses are not, so read a report before sharing it.

## Your own scenarios

A scenario file lists steps and what each must do, including the exact reason a
bad contract must be rejected. Start from [`scenarios/example.json`](scenarios/example.json):

```sh
pruvstudio --workspace scenarios scenario run --file example.json
```

## CI

[`ci.yml`](.github/workflows/ci.yml) builds the pinned compiler, runs a passing
contract, checks that a false one fails, runs the core scenarios, and uploads
the reports even when a step fails.

## Upstream native tests

```sh
(cd /path/to/parano1d && cargo fetch --locked)
pruvstudio --parano1d-src /path/to/parano1d scenario run --suite upstream
```

This builds and runs code from that checkout, offline, and is slow the first
time. The checkout must be unmodified and at the commit above.

## Documentation

- [Research](docs/research.md) and [environment report](docs/environment.md)
- [Scenario coverage](docs/scenarios.md)
- [Decisions](docs/decisions.md)
- [Product brief and requirements](docs/handoff/)

## License

Not selected yet.
