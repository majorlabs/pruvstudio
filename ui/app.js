// The page shows what the runner reports. It never decides a status itself.
const $main = document.getElementById("main");
const $say = document.getElementById("say");

// The token arrives in the link's fragment, which browsers do not send anywhere.
let token = "";
function readToken() {
  const given = location.hash.match(/^#([0-9a-f]{48})$/);
  if (given) {
    sessionStorage.setItem("token", given[1]);
    history.replaceState(null, "", "/#/check");
  }
  token = sessionStorage.getItem("token") ?? "";
}
readToken();

async function call(path, body) {
  let response;
  try {
    response = await fetch(path, {
      method: body ? "POST" : "GET",
      headers: { "X-Pruvstudio-Token": token },
      body: body && JSON.stringify(body),
    });
  } catch {
    throw Error("Pruv Studio is not running. Start it again in your terminal and open the new link.");
  }
  if (!response.ok) throw Error((await response.json()).error);
  return response;
}
const get = async (path) => (await call(path)).json();

// Text only: nothing from a contract, log or report is ever treated as HTML.
function el(tag, props = {}, ...children) {
  const [name, ...classes] = tag.split(".");
  const node = document.createElement(name);
  if (classes.length) node.className = classes.join(" ");
  for (const [key, value] of Object.entries(props)) {
    if (key.startsWith("on")) node.addEventListener(key.slice(2), value);
    else if (key in node) node[key] = value;
    else node.setAttribute(key, value);
  }
  node.append(...children.flat(Infinity).filter((child) => child != null && child !== false));
  return node;
}
const squash = (text) => text.replace(/ /g, "");
const tag = (status) => el(`span.tag.${squash(status ?? "Unknown")}`, {}, status ?? "Unfinished");
const show = (...nodes) => $main.replaceChildren(...nodes.flat(Infinity).filter(Boolean));
const problem = (error) => el("p.note.bad", { role: "alert" }, error.message);
const when = (stamp) => (stamp ? new Date(stamp).toLocaleString() : "");
const prose = (text) => text.split("`").map((part, i) => (i % 2 ? el("code", {}, part) : part));

const names = {
  inputs: "Read files", check: "Check", verify: "Verify", build: "Build",
  smt: "Export proof query", "inputs-unchanged": "Files unchanged",
};

function stepView(step, runId, artifacts) {
  const label = step.scenario_id ? step.title : (names[step.step_id] ?? step.title);
  const optional = step.required ? "" : " (optional)";
  const bar = el("summary", {}, el("div.bar", {}, el("b", {}, label), el("span", {}, step.status + optional)));
  const more = el("div.more", {}, el("pre", {}, step.summary));
  if (step.hint) more.append(el("p", {}, prose(step.hint)));
  const facts = [
    ["Expected", step.expected], ["Code", step.diagnostic_code],
    ["Tool", step.tool && `${step.tool} ${step.tool_version}`],
    ["Command", step.command.join(" ")],
    ["Took", step.command.length && `${step.duration_ms} ms, exit code ${step.exit_code ?? "none"}`],
  ].filter(([, value]) => value);
  if (facts.length) more.append(el("dl", {}, facts.map(([k, v]) => [el("dt", {}, k), el("dd", {}, v)])));
  for (const [name, id] of [["Output", step.stdout_artifact], ["Errors", step.stderr_artifact]]) {
    const file = artifacts?.find((item) => item.id === id);
    if (!file?.bytes) continue;
    const log = el("details", {}, el("summary", {}, `${name} from the tool (${file.bytes} bytes)`));
    log.addEventListener("toggle", async () => {
      if (!log.open || log.children.length > 1) return;
      try { log.append(el("pre", {}, await (await fileOf(runId, file.path)).text())); }
      catch (error) { log.append(problem(error)); }
    });
    more.append(log);
  }
  const open = step.status !== "Passed" && step.status !== "Not Run" && runId != null;
  return el(`li.${squash(step.status)}`, {}, el("details", { open }, bar, more));
}

const fileOf = (runId, path) => call(`/api/file/${encodeURIComponent(runId)}?path=${encodeURIComponent(path)}`);
async function download(runId, path) {
  const url = URL.createObjectURL(await (await fileOf(runId, path)).blob());
  el("a", { href: url, download: `${runId}-${path.split("/").pop()}` }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

/** Follow the active run in `box`, then hand over to its saved report. */
async function follow(box) {
  const mine = view;
  for (;;) {
    const live = await get("/api/live");
    if (mine !== view) return;
    if (!live.busy) {
      if (live.error) return box.replaceChildren(problem(Error(live.error)));
      $say.textContent = `Finished: ${live.status}`;
      location.hash = `#/reports/${live.run_id}`;
      return;
    }
    const stop = el("button.plain", { type: "button", onclick: () => call("/api/cancel", {}) }, "Stop");
    const rows = live.steps.map((step) => stepView(step, null));
    const now = live.running?.title ?? (live.steps.length ? null : "Getting the tools ready");
    if (now) rows.push(el("li.Running", {}, el("div.bar", {}, el("b", {}, now), el("span", {}, "Running"))));
    box.replaceChildren(el("h2", {}, live.title), el("p.soft", {}, live.scenario ?? ""), el("ol.steps", {}, rows), stop);
    await new Promise((done) => setTimeout(done, 400));
  }
}

async function start(path, body, box) {
  try { await call(path, body); await follow(box); }
  catch (error) { box.replaceChildren(problem(error)); }
}

const line = (summary) => Number(summary?.match(/\.pruv:(\d+):\d+: /)?.[1]);
function sourceView(text, marked) {
  const lines = text.replace(/\n$/, "").split("\n");
  // An unclosed block is reported just past the last line.
  while (lines.length < marked && lines.length < 5000) lines.push("");
  return el("pre.source", { tabIndex: 0 }, lines.map((row, i) => el(i + 1 === marked ? "span.here" : "span", {}, row || " ")));
}

const pages = {
  async check() {
    const { path, files } = await get("/api/workspace");
    const contracts = files.filter((file) => file.endsWith(".pruv"));
    const heading = [el("h1", {}, "Test a contract"), el("p.soft", {}, "Folder: ", el("code", {}, path))];
    if (!contracts.length) {
      return show(heading, el("div.note", {}, el("p", {}, "There are no .pruv files in this folder."),
        el("p", {}, "Add your contract here, then reload. To use another folder, stop Pruv Studio and start it with ", el("code", {}, "--workspace FOLDER"), ".")));
    }
    const last = JSON.parse(sessionStorage.getItem("last") ?? "{}");
    const pick = (id, items, chosen) => el("select", { id }, items.map(([value, text]) => el("option", { value, selected: value === chosen }, text)));
    const source = pick("source", contracts.map((file) => [file, file]), last.source);
    const jsons = files.filter((file) => file.endsWith(".json"));
    const params = pick("params", [["", "None"], ...jsons.map((file) => [file, file])], last.params ?? "");
    const verify = el("input", { type: "checkbox", id: "verify", checked: !last.skip_verify });
    const box = el("section", { "aria-label": "Progress" });
    const code = el("section", { "aria-label": "Contract source" });
    const preview = async () => {
      try { code.replaceChildren(el("h2", {}, source.value), sourceView((await get(`/api/source?path=${encodeURIComponent(source.value)}`)).text)); }
      catch (error) { code.replaceChildren(problem(error)); }
    };
    source.addEventListener("change", preview);
    const form = el("form", { onsubmit: async (event) => {
      event.preventDefault();
      const body = { source: source.value, params: params.value || null, skip_verify: !verify.checked };
      sessionStorage.setItem("last", JSON.stringify(body));
      form.hidden = code.hidden = true;
      await start("/api/run", body, box);
      form.hidden = code.hidden = false;
    } },
      el("div", {}, el("label", { htmlFor: "source" }, "Contract"), source),
      el("div", {}, el("label", { htmlFor: "params" }, "Settings (parameter file)"), params),
      el("label.tick.full", {}, verify, "Verify its rules with Z3"),
      el("div.full", {}, el("button", {}, "Run checks")));
    show(heading, form, box, code);
    if ((await get("/api/live")).busy) { form.hidden = code.hidden = true; return follow(box); }
    await preview();
  },

  async scenarios() {
    const { scenarios } = await get("/api/scenarios");
    const box = el("section", { "aria-label": "Progress" });
    const suites = {
      core: ["Core tests", "Check that the compiler and verifier accept good contracts and reject bad ones. Takes a few seconds."],
      upstream: ["Parano1d's own tests", "Build and run tests from the Parano1d source code. Needs --parano1d-src, and is slow the first time."],
      live: ["Live network tests", "Pruv Studio cannot run these yet. It shows what your computer is missing."],
    };
    const list = el("div");
    const run = async (body) => { list.hidden = true; scrollTo(0, 0); await start("/api/scenarios", body, box); list.hidden = false; };
    for (const [id, [title, about]] of Object.entries(suites)) {
      const items = scenarios.filter((item) => item.suite === id);
      list.append(el("h2", {}, title), el("p.soft", {}, about),
        el("button", { type: "button", onclick: () => run({ suite: id }) }, id === "live" ? "Show what is missing" : `Run all ${items.length}`),
        el("ul.list", {}, items.map((item) => el("li", {},
          el("div.grow", {}, el("b", {}, item.title), el("div.soft", {}, prose(item.purpose))),
          el("button.plain", { type: "button", "aria-label": `Run: ${item.title}`, onclick: () => run({ ids: [item.id] }) }, "Run")))));
    }
    show(el("h1", {}, "Scenarios"), box, list);
    if ((await get("/api/live")).busy) { list.hidden = true; await follow(box); }
  },

  async reports(id) {
    if (id) return reportPage(id);
    const runs = await get("/api/runs");
    show(el("h1", {}, "Reports"), runs.length
      ? el("ul.list", {}, runs.map((run) => el("li", {}, tag(run.status),
          el("a.grow", { href: `#/reports/${run.id}` }, run.source ?? (run.scenarios ? `${run.scenarios} scenario${run.scenarios > 1 ? "s" : ""}` : run.id)),
          el("span.soft", {}, when(run.started_at)))))
      : el("p", {}, "No reports yet. ", el("a", { href: "#/check" }, "Test a contract"), " to make the first one."));
  },

  async setup() {
    show(el("h1", {}, "Setup"), el("p", {}, "Checking your tools…"));
    const mine = view, tools = await get("/api/tools");
    if (mine !== view) return;
    const row = (tool) => {
      const badge = tag(tool.status);
      if (tool.required && tool.status !== "Ready") badge.classList.add("need");
      return el("li", {}, badge, el("div.grow", {},
        el("b", {}, tool.name), " ", el("span.soft", {}, tool.version ?? ""),
        el("div.soft", {}, `${tool.needed_for}: ${tool.detail}`), tool.remedy && el("p", {}, prose(tool.remedy))));
    };
    const needed = tools.filter((tool) => tool.required), extra = tools.filter((tool) => !tool.required);
    const ready = needed.every((tool) => tool.status === "Ready");
    show(el("h1", {}, "Setup"),
      el("p", {}, ready ? "You can check, verify and build contracts." : "Something you need is missing."),
      el("button.plain", { type: "button", onclick: () => route() }, "Check again"),
      el("h2", {}, "Needed"), el("ul.list", {}, needed.map(row)),
      el("h2", {}, "Only for Parano1d's own tests and live tests"), el("ul.list", {}, extra.map(row)));
  },
};

async function reportPage(id) {
  const report = await get(`/api/runs/${encodeURIComponent(id)}`);
  const count = (status) => report.steps.filter((step) => step.status === status).length;
  const tally = ["Passed", "Failed", "Blocked", "Skipped", "Not Run"].filter(count).map((s) => `${count(s)} ${s.toLowerCase()}`).join(", ");
  const rows = (steps) => el("ol.steps", {}, steps.map((step) => stepView(step, id, report.artifacts)));
  const own = report.steps.filter((step) => !step.scenario_id);
  const facts = [
    ["Contract", report.source && `${report.source.path} (sha256 ${report.source.sha256})`],
    ["Settings", report.parameters && `${report.parameters.path} (sha256 ${report.parameters.sha256})`],
    ["Started", when(report.started_at)], ["Clean-up", report.cleanup],
    ["Same run in a terminal", report.reproduce.join(" ")],
    ...report.toolchain.filter((tool) => tool.required).map((tool) => [tool.name, `${tool.version ?? "none"} (${tool.status})`]),
  ].filter(([, value]) => value);
  const failed = report.steps.find((step) => step.status === "Failed" && line(step.summary));
  const source = report.artifacts.find((item) => item.id === "source");
  const save = (path, text) => el("button.plain", { type: "button", onclick: () => download(id, path).catch((e) => $main.prepend(problem(e))) }, text);
  const extra = report.artifacts.filter((item) => ["contract-definition", "smt-query"].includes(item.kind) && !report.scenarios.length);
  show(el("p", {}, el("a", { href: "#/reports" }, "All reports")),
    el("h1", {}, report.source?.path ?? `${report.scenarios.length} scenario${report.scenarios.length === 1 ? "" : "s"}`),
    el("p.row", {}, tag(report.status), tally),
    own.length && rows(own),
    failed && source && [el("h2", {}, `Line ${line(failed.summary)}`), sourceView(await (await fileOf(id, source.path)).text(), line(failed.summary))],
    report.scenarios.map((item) => [el("h2", {}, item.title), el("p.soft", {}, prose(item.purpose)), rows(report.steps.filter((step) => step.scenario_id === item.scenario_id))]),
    el("div.row", {}, save("report.html", "Download report"), save("report.json", "Download JSON"),
      extra.map((item) => save(item.path, item.kind === "smt-query" ? "Download proof query" : "Download contract definition"))),
    el("h2", {}, "Details"), el("dl", {}, facts.map(([k, v]) => [el("dt", {}, k), el("dd", {}, v)])),
    el("p.soft", {}, "Verify checks each rule for one successful call from any starting state. It does not prove the whole contract is right, and this is not a security audit."));
}

let view = 0;
async function route() {
  view += 1;
  const mine = view;
  const [, page = "check", id] = location.hash.match(/^#\/(\w+)(?:\/([\w-]+))?/) ?? [];
  for (const link of document.querySelectorAll("nav a")) {
    if (link.hash === `#/${page}`) link.setAttribute("aria-current", "page");
    else link.removeAttribute("aria-current");
  }
  try { await (pages[page] ?? pages.check)(id && decodeURIComponent(id)); }
  catch (error) { if (mine === view) show(problem(error)); }
}
addEventListener("hashchange", () => { readToken(); scrollTo(0, 0); $main.focus({ preventScroll: true }); route(); });
route();
