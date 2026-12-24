use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use clap::{Args, Parser, Subcommand};
use pruvstudio::{
    model::{Status, ToolStatus},
    pruv::Command as Pruv,
    runner::{select, Event, Inputs, Runner},
    scenario::Catalog,
    server,
    toolchain::{survey, Selection},
    workspace::{write_new, Workspace},
};

/// Test Parano1d Pruv contracts with the official toolchain.
///
/// Exit codes: 0 all required steps passed, 1 a required step failed,
/// 2 the command itself was wrong, 3 blocked or incomplete.
#[derive(Parser)]
#[command(name = "pruvstudio", version)]
struct Cli {
    #[command(flatten)]
    options: Options,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Options {
    /// Directory holding your contracts. Reports go to .pruvstudio inside it.
    #[arg(long, global = true, default_value = ".")]
    workspace: PathBuf,
    /// Official pruv compiler. Default: search PATH.
    #[arg(long, global = true, env = "PRUVSTUDIO_PRUV")]
    pruv: Option<PathBuf>,
    /// Z3 solver. Default: search PATH.
    #[arg(long, global = true, env = "PRUVSTUDIO_Z3")]
    z3: Option<PathBuf>,
    /// Parano1d source checkout, for upstream native tests. Its code is built and run.
    #[arg(long, global = true, env = "PRUVSTUDIO_PARANO1D_SRC")]
    parano1d_src: Option<PathBuf>,
    /// Accept an ABI 3 compiler or checkout these adapters were not tested with.
    #[arg(long, global = true)]
    allow_unqualified: bool,
    /// Seconds allowed for each compiler or verifier command.
    #[arg(long, global = true, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..=3600))]
    timeout: u64,
    /// Print the full JSON result to stdout.
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Args)]
struct Contract {
    /// A .pruv file inside the workspace.
    source: PathBuf,
    /// JSON parameters in the official format.
    #[arg(long)]
    params: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Show which tools are ready and how to get the rest. Changes nothing.
    Doctor,
    /// Check source, parameters, policy and ABI limits.
    Check(Contract),
    /// Check, then verify the declared postconditions with Z3.
    Verify(Contract),
    /// Check, then build the contract definition.
    Build(Contract),
    /// Check, verify, build and export the SMT-LIB query.
    Run {
        #[command(flatten)]
        contract: Contract,
        /// Leave verification out. The report shows it as Skipped.
        #[arg(long)]
        skip_verify: bool,
    },
    /// Open the visual workspace in your browser. Only this computer can reach it.
    Ui {
        /// Port on 127.0.0.1. 0 picks a free one.
        #[arg(long, default_value_t = 7878)]
        port: u16,
    },
    /// List or run test scenarios.
    Scenario {
        #[command(subcommand)]
        command: ScenarioCommand,
    },
    /// List earlier runs in this workspace.
    Runs,
    /// Copy a run's reports, logs and artifacts to a new directory.
    Export {
        run_id: String,
        /// Must not exist yet.
        #[arg(long)]
        to: PathBuf,
    },
}

#[derive(Subcommand)]
enum ScenarioCommand {
    List {
        /// Scenario file in the workspace. Default: the built-in catalog.
        #[arg(long)]
        file: Option<PathBuf>,
    },
    Run {
        /// Scenario IDs. Default: the whole suite.
        ids: Vec<String>,
        /// core, upstream, live or all; for --file, its own suites (default all).
        #[arg(long, conflicts_with = "ids")]
        suite: Option<String>,
        #[arg(long)]
        file: Option<PathBuf>,
    },
}

fn json<T: serde::Serialize>(value: &T) -> Result<(), String> {
    println!("{}", serde_json::to_string_pretty(value).map_err(|error| error.to_string())?);
    Ok(())
}

fn doctor(selection: &Selection, as_json: bool) -> Result<u8, String> {
    let probes = survey(selection)?;
    if as_json {
        json(&probes)?;
    } else {
        for probe in &probes {
            println!(
                "{:<17} {:<15} {} {}",
                probe.status.label(),
                probe.name,
                probe.version.as_deref().unwrap_or("-"),
                if probe.required { "" } else { "(optional)" }
            );
            println!("{:18}{}: {}", "", probe.needed_for, probe.detail);
            if let Some(remedy) = &probe.remedy {
                println!("{:18}{remedy}", "");
            }
        }
    }
    let ready = probes.iter().all(|probe| !probe.required || probe.status == ToolStatus::Ready);
    Ok(if ready { 0 } else { 3 })
}

fn catalog(workspace: &Workspace, file: Option<&Path>) -> Result<(Catalog, Inputs), String> {
    let Some(file) = file else {
        return Ok((Catalog::builtin(), Inputs::Builtin));
    };
    let path = workspace.input(file)?;
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", file.display()))?;
    let catalog = Catalog::parse(&text).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok((catalog, Inputs::Directory(path.parent().unwrap_or(&workspace.root).to_owned())))
}

fn print_progress(event: Event) {
    match event {
        Event::Scenario(title) => eprintln!("{title}"),
        Event::Started(_) => {}
        Event::Finished(step) => {
            eprintln!("  {} {:<8} {}", step.status.icon(), step.status.label(), step.title);
            if step.status != Status::Passed {
                eprintln!("             {}", step.summary);
                if let Some(hint) = &step.hint {
                    eprintln!("             Hint: {hint}");
                }
            }
        }
    }
}

fn conclude(runner: Runner, as_json: bool) -> Result<u8, String> {
    let (report, directory) = runner.finish()?;
    if as_json {
        json(&report)?;
    }
    let optional =
        report.steps.iter().filter(|step| !step.required && step.status != Status::Passed).count();
    let note = if optional > 0 {
        format!(" ({optional} optional step(s) did not pass)")
    } else {
        String::new()
    };
    eprintln!("\n{} {}{note}", report.status.icon(), report.status.label());
    let show = |line: String| if as_json { eprintln!("{line}") } else { println!("{line}") };
    show(format!("JSON report: {}", directory.join("report.json").display()));
    show(format!("HTML report: {}", directory.join("report.html").display()));
    Ok(report.status.exit_code())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let fail = |error: std::io::Error| format!("export {}: {error}", from.display());
    fs::create_dir(to).map_err(|error| format!("create {}: {error}", to.display()))?;
    for entry in fs::read_dir(from).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let kind = entry.file_type().map_err(fail)?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            write_new(&target, &fs::read(entry.path()).map_err(fail)?).map_err(fail)?;
        }
    }
    Ok(())
}

fn run(cli: Cli) -> Result<u8, String> {
    let options = &cli.options;
    let selection = Selection {
        pruv: options.pruv.clone(),
        z3: options.z3.clone(),
        parano1d_src: options.parano1d_src.clone(),
        allow_unqualified: options.allow_unqualified,
    };
    if matches!(cli.command, Command::Doctor) {
        return doctor(&selection, options.json);
    }
    let workspace = Workspace::open(&options.workspace)?;
    let start = |kind: &str| {
        let reproduce = std::iter::once("pruvstudio".to_owned())
            .chain(std::env::args_os().skip(1).map(|part| part.to_string_lossy().into_owned()))
            .collect();
        eprintln!("Workspace {}", workspace.root.display());
        Runner::start(
            workspace.clone(),
            kind,
            &selection,
            Duration::from_secs(options.timeout),
            reproduce,
            Box::new(print_progress),
        )
    };
    let contract = |kind: &str, input: &Contract, commands: &[Pruv], skip_verify: bool| {
        let mut runner = start(kind)?;
        runner.contract(&input.source, input.params.as_deref(), commands, skip_verify);
        conclude(runner, options.json)
    };
    match &cli.command {
        Command::Doctor => unreachable!("handled above"),
        Command::Ui { port } => {
            server::serve(workspace, selection, Duration::from_secs(options.timeout), *port)?;
            Ok(0)
        }
        Command::Check(input) => contract("check", input, &[Pruv::Check], false),
        Command::Verify(input) => contract("verify", input, &[Pruv::Check, Pruv::Verify], false),
        Command::Build(input) => contract("build", input, &[Pruv::Check, Pruv::Build], false),
        Command::Run { contract: input, skip_verify } => contract(
            "contract",
            input,
            &[Pruv::Check, Pruv::Verify, Pruv::Build, Pruv::Smt],
            *skip_verify,
        ),
        Command::Scenario { command: ScenarioCommand::List { file } } => {
            let (catalog, _) = catalog(&workspace, file.as_deref())?;
            if options.json {
                json(&catalog)?;
            } else {
                for scenario in &catalog.scenarios {
                    println!(
                        "{:<10} {:<26} {}{}",
                        scenario.suite,
                        scenario.id,
                        scenario.title,
                        if scenario.required { "" } else { " (optional)" }
                    );
                }
            }
            Ok(0)
        }
        Command::Scenario { command: ScenarioCommand::Run { ids, suite, file } } => {
            let (catalog, inputs) = catalog(&workspace, file.as_deref())?;
            let suite = suite.as_deref().unwrap_or(if file.is_some() { "all" } else { "core" });
            let chosen = select(catalog.scenarios, ids, Some(suite))?;
            let mut runner = start("scenario")?;
            for scenario in &chosen {
                runner.scenario(scenario, &inputs);
            }
            conclude(runner, options.json)
        }
        Command::Runs => {
            for (id, report) in workspace.history()? {
                match report {
                    Some(report) => println!(
                        "{id}  {:<8} {:<9} {}",
                        report.status.label(),
                        report.kind,
                        report.source.map(|source| source.path).unwrap_or_default()
                    ),
                    None => println!("{id}  incomplete"),
                }
            }
            Ok(0)
        }
        Command::Export { run_id, to } => {
            copy_tree(&workspace.run(run_id)?, to)?;
            println!("{}", to.join("report.json").display());
            Ok(0)
        }
    }
}

fn main() -> ExitCode {
    #[cfg(unix)]
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        // The process runner polls this flag, stops its children and lets the
        // report be written.
        let _ = signal_hook::flag::register(signal, pruvstudio::process::cancelled().clone());
    }
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(2)
        }
    }
}
