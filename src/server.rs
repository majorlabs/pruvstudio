//! The visual workspace: a local page over the same `Runner` as the CLI.
//!
//! It listens on 127.0.0.1 only. Every API call needs the random token from the
//! printed link, and the Host header must be local, so other websites open in
//! the same browser cannot start runs or read reports.

use std::{
    fs,
    io::Read,
    net::Ipv4Addr,
    path::Path,
    sync::{atomic::Ordering, Arc, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
    time::Duration,
};

use serde::Deserialize;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::{
    model::{Status, Step},
    process,
    pruv::Command,
    runner::{select, Event, Inputs, Runner},
    scenario::Catalog,
    toolchain::{survey, Selection},
    workspace::{describe, Workspace},
};

const PAGE: &str = include_str!("../ui/index.html");
const SCRIPT: &str = include_str!("../ui/app.js");
const STYLE: &str = include_str!("../ui/app.css");
const FONT: &[u8] = include_bytes!("../ui/schibsted-grotesk.woff2");
const LOGO: &[u8] = include_bytes!("../brand/logo.png");

const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
const MAX_BODY: u64 = 16 * 1024;

/// The run in progress, or the last one, as the page sees it.
#[derive(Default)]
struct Live {
    busy: bool,
    /// Stop was pressed on the page, as opposed to Ctrl+C in the terminal.
    stopping: bool,
    title: String,
    scenario: Option<String>,
    running: Option<Step>,
    steps: Vec<Step>,
    run_id: Option<String>,
    status: Option<Status>,
    error: Option<String>,
}

struct App {
    workspace: Workspace,
    selection: Selection,
    timeout: Duration,
    token: String,
    port: u16,
    live: Arc<Mutex<Live>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContractRequest {
    source: String,
    params: Option<String>,
    skip_verify: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ScenarioRequest {
    suite: Option<String>,
    #[serde(default)]
    ids: Vec<String>,
}

type Reply = Response<std::io::Cursor<Vec<u8>>>;
type Answer = Result<Value, (u16, String)>;

fn lock(live: &Mutex<Live>) -> MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}

fn token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| format!("no secure random source: {error}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub fn serve(
    workspace: Workspace,
    selection: Selection,
    timeout: Duration,
    port: u16,
) -> Result<(), String> {
    let server = Server::http((Ipv4Addr::LOCALHOST, port)).map_err(|error| {
        format!("could not listen on 127.0.0.1:{port}: {error}. Try another --port")
    })?;
    let port = server.server_addr().to_ip().map_or(port, |address| address.port());
    let mut app = App {
        workspace,
        selection,
        timeout,
        token: token()?,
        port,
        live: Arc::default(),
        worker: None,
    };
    eprintln!("Workspace {}", app.workspace.root.display());
    eprintln!("Open this link in your browser. Press Ctrl+C here to stop.");
    println!("http://127.0.0.1:{port}/#{}", app.token);
    // Stop on the page sets the same flag as Ctrl+C, but the run clears it when
    // it ends. If the flag is still set afterwards, it was Ctrl+C: stop serving.
    loop {
        if process::cancelled().load(Ordering::Relaxed) && !lock(&app.live).busy {
            break;
        }
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => app.handle(request),
            Ok(None) => {}
            Err(error) => return Err(format!("local server: {error}")),
        }
    }
    Ok(())
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("static header")
}

fn respond(status: u16, kind: &str, body: Vec<u8>) -> Reply {
    Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", kind))
        .with_header(header("Content-Security-Policy", POLICY))
        .with_header(header("X-Content-Type-Options", "nosniff"))
        .with_header(header("Referrer-Policy", "no-referrer"))
        .with_header(header("Cache-Control", "no-store"))
}

fn sent<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|header| header.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|header| header.value.as_str())
}

/// Length is not secret; the content comparison takes constant time.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Decode `%XX` in a query value.
fn decode(text: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

fn missing(error: String) -> (u16, String) {
    (404, error)
}

impl App {
    fn handle(&mut self, mut request: Request) {
        let reply = self.route(&mut request);
        // The browser may have gone away; nothing useful can be done.
        let _ = request.respond(reply);
    }

    fn route(&mut self, request: &mut Request) -> Reply {
        let local = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)];
        if !sent(request, "Host").is_some_and(|host| local.iter().any(|name| name == host)) {
            return respond(403, "text/plain", b"Not a local address".to_vec());
        }
        let url = request.url().to_owned();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let get = *request.method() == Method::Get;
        if !path.starts_with("/api/") {
            return match path {
                "/" if get => respond(200, "text/html; charset=utf-8", PAGE.into()),
                "/app.js" if get => respond(200, "text/javascript; charset=utf-8", SCRIPT.into()),
                "/app.css" if get => respond(200, "text/css; charset=utf-8", STYLE.into()),
                "/font.woff2" if get => respond(200, "font/woff2", FONT.into()),
                "/logo.png" if get => respond(200, "image/png", LOGO.into()),
                _ => respond(404, "text/plain", b"Not found".to_vec()),
            };
        }
        if !sent(request, "X-Pruvstudio-Token").is_some_and(|given| same(given, &self.token)) {
            return self.reply(Err((401, "Open the link printed in your terminal.".into())));
        }
        if let (true, Some(id)) = (get, path.strip_prefix("/api/file/")) {
            let wanted = query.strip_prefix("path=").and_then(decode).unwrap_or_default();
            return match self.run_file(id, &wanted) {
                Ok(bytes) => respond(200, "application/octet-stream", bytes),
                Err(error) => self.reply(Err(missing(error))),
            };
        }
        let answer = if get { self.read(path, query) } else { self.act(path, request) };
        self.reply(answer)
    }

    fn reply(&self, answer: Answer) -> Reply {
        let (status, value) = match answer {
            Ok(value) => (200, value),
            Err((status, error)) => (status, json!({ "error": error })),
        };
        respond(status, "application/json", value.to_string().into_bytes())
    }

    fn read(&self, path: &str, query: &str) -> Answer {
        match path {
            "/api/workspace" => Ok(json!({
                "path": self.workspace.root.display().to_string(),
                "files": self.workspace.files(),
                "version": env!("CARGO_PKG_VERSION"),
            })),
            "/api/source" => {
                let wanted = query.strip_prefix("path=").and_then(decode).unwrap_or_default();
                let file = self.workspace.input(Path::new(&wanted)).map_err(missing)?;
                if file.extension().is_none_or(|extension| extension != "pruv") {
                    return Err((400, "only .pruv files can be shown".into()));
                }
                describe(&file, wanted).map_err(|error| (400, error))?;
                let bytes = fs::read(&file).map_err(|error| missing(error.to_string()))?;
                Ok(json!({ "text": String::from_utf8_lossy(&bytes) }))
            }
            "/api/tools" => survey(&self.selection)
                .and_then(|probes| serde_json::to_value(probes).map_err(|error| error.to_string()))
                .map_err(|error| (500, error)),
            "/api/scenarios" => {
                serde_json::to_value(Catalog::builtin()).map_err(|error| (500, error.to_string()))
            }
            "/api/runs" => {
                let runs = self.workspace.history().map_err(|error| (500, error))?;
                Ok(runs
                    .into_iter()
                    .rev()
                    .take(200)
                    .map(|(id, report)| {
                        json!({
                            "id": id,
                            "status": report.as_ref().map(|report| report.status),
                            "kind": report.as_ref().map(|report| &report.kind),
                            "started_at": report.as_ref().map(|report| &report.started_at),
                            "source": report.as_ref().and_then(|report| report.source.as_ref()).map(|source| &source.path),
                            "scenarios": report.as_ref().map_or(0, |report| report.scenarios.len()),
                        })
                    })
                    .collect())
            }
            "/api/live" => {
                let live = lock(&self.live);
                Ok(json!({
                    "busy": live.busy, "title": live.title, "scenario": live.scenario,
                    "running": live.running, "steps": live.steps, "run_id": live.run_id,
                    "status": live.status, "error": live.error,
                }))
            }
            _ => match path.strip_prefix("/api/runs/") {
                Some(id) => {
                    let report = self.workspace.report(id).map_err(missing)?;
                    serde_json::to_value(report).map_err(|error| (500, error.to_string()))
                }
                None => Err((404, "Not found".into())),
            },
        }
    }

    /// Reports and the artifacts they list; nothing else in the directory.
    fn run_file(&self, id: &str, wanted: &str) -> Result<Vec<u8>, String> {
        let listed = ["report.html", "report.json"].contains(&wanted)
            || self.workspace.report(id)?.artifacts.iter().any(|item| item.path == wanted);
        // The report is a file someone could edit, so check the shape as well.
        let plain = !wanted.starts_with('/') && !wanted.split('/').any(|part| part == "..");
        if !listed || !plain {
            return Err("no such file in this run".into());
        }
        fs::read(self.workspace.run(id)?.join(wanted)).map_err(|error| error.to_string())
    }

    fn act(&mut self, path: &str, request: &mut Request) -> Answer {
        if *request.method() != Method::Post {
            return Err((405, "Not allowed".into()));
        }
        let mut body = String::new();
        request
            .as_reader()
            .take(MAX_BODY)
            .read_to_string(&mut body)
            .map_err(|error| (400, error.to_string()))?;
        let bad = |error: serde_json::Error| (400, error.to_string());
        match path {
            "/api/cancel" => {
                // Held while setting the flag, so the run cannot end in between.
                let mut live = lock(&self.live);
                if live.busy {
                    live.stopping = true;
                    process::cancelled().store(true, Ordering::Relaxed);
                }
                Ok(json!({}))
            }
            "/api/run" => {
                let ask: ContractRequest = serde_json::from_str(&body).map_err(bad)?;
                let mut reproduce = vec!["pruvstudio".to_owned(), "run".into(), ask.source.clone()];
                if let Some(params) = &ask.params {
                    reproduce.extend(["--params".into(), params.clone()]);
                }
                if ask.skip_verify {
                    reproduce.push("--skip-verify".into());
                }
                self.begin("contract", ask.source.clone(), reproduce, move |runner| {
                    runner.contract(
                        Path::new(&ask.source),
                        ask.params.as_deref().map(Path::new),
                        &[Command::Check, Command::Verify, Command::Build, Command::Smt],
                        ask.skip_verify,
                    );
                })
            }
            "/api/scenarios" => {
                let ask: ScenarioRequest = serde_json::from_str(&body).map_err(bad)?;
                let suite = ask.suite.as_deref().unwrap_or("core");
                let chosen = select(Catalog::builtin().scenarios, &ask.ids, Some(suite))
                    .map_err(|error| (400, error))?;
                let mut reproduce: Vec<String> =
                    ["pruvstudio", "scenario", "run"].map(Into::into).into();
                if ask.ids.is_empty() {
                    reproduce.extend(["--suite".into(), suite.into()]);
                }
                reproduce.extend(ask.ids.iter().cloned());
                let title = match chosen.as_slice() {
                    [only] => only.title.clone(),
                    many => format!("{} scenarios", many.len()),
                };
                self.begin("scenario", title, reproduce, move |runner| {
                    for scenario in &chosen {
                        runner.scenario(scenario, &Inputs::Builtin);
                    }
                })
            }
            _ => Err((404, "Not found".into())),
        }
    }

    /// Start one run in the background. Only one can be active.
    fn begin(
        &mut self,
        kind: &'static str,
        title: String,
        reproduce: Vec<String>,
        work: impl FnOnce(&mut Runner) + Send + 'static,
    ) -> Answer {
        {
            let mut live = lock(&self.live);
            if live.busy {
                return Err((409, "Another run is still going.".into()));
            }
            *live = Live { busy: true, title, ..Live::default() };
        }
        if let Some(previous) = self.worker.take() {
            let _ = previous.join();
        }
        let (workspace, selection, timeout) =
            (self.workspace.clone(), self.selection.clone(), self.timeout);
        let live = self.live.clone();
        self.worker = Some(std::thread::spawn(move || {
            // If anything panics, the page must not wait forever.
            let done = Finish(live.clone());
            let seen = live.clone();
            let watcher = Box::new(move |event: Event| {
                let mut live = lock(&seen);
                match event {
                    Event::Scenario(title) => live.scenario = Some(title.to_owned()),
                    Event::Started(step) => live.running = Some(step.clone()),
                    Event::Finished(step) => {
                        live.running = None;
                        live.steps.push(step.clone());
                    }
                }
            });
            let result = Runner::start(workspace, kind, &selection, timeout, reproduce, watcher)
                .and_then(|mut runner| {
                    work(&mut runner);
                    runner.finish()
                });
            {
                let mut live = lock(&live);
                match result {
                    Ok((report, _)) => {
                        live.run_id = Some(report.run_id);
                        live.status = Some(report.status);
                    }
                    Err(error) => live.error = Some(error),
                }
            }
            drop(done);
        }));
        Ok(json!({}))
    }
}

struct Finish(Arc<Mutex<Live>>);

impl Drop for Finish {
    fn drop(&mut self) {
        let mut live = lock(&self.0);
        live.busy = false;
        live.running = None;
        if live.status.is_none() && live.error.is_none() {
            live.error = Some("The run stopped unexpectedly.".into());
        }
        if live.stopping {
            process::cancelled().store(false, Ordering::Relaxed);
        }
    }
}
