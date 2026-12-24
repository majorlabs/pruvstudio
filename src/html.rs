//! Renders the report model as one self-contained page: no scripts, no
//! external requests, everything escaped.

use crate::model::{Layer, Report, Status, Step, ToolStatus};

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Escaped text with `code` spans.
fn prose(text: &str) -> String {
    let parts: Vec<String> = text.split('`').map(escape).collect();
    if parts.len() % 2 == 0 {
        return escape(text);
    }
    let mut out = String::new();
    for (index, part) in parts.iter().enumerate() {
        if index % 2 == 1 {
            out.push_str(&format!("<code>{part}</code>"));
        } else {
            out.push_str(part);
        }
    }
    out
}

const STYLE: &str = "
:root{color-scheme:light dark;--bg:#fff;--fg:#1b1f24;--soft:#59636e;--line:#d5dae0;--panel:#f5f7f9;--pass:#176639;--fail:#b3261e;--wait:#8a5300}
@media(prefers-color-scheme:dark){:root{--bg:#14171a;--fg:#e8ebee;--soft:#a3adb8;--line:#333a42;--panel:#1c2125;--pass:#6fd39a;--fail:#ff9a90;--wait:#f0b95b}}
*{box-sizing:border-box}
body{margin:0 auto;max-width:62rem;padding:2rem 1.25rem 4rem;background:var(--bg);color:var(--fg);font:1rem/1.55 system-ui,sans-serif}
h1{font-size:1.6rem;margin:0 0 .25rem}h2{font-size:1.15rem;margin:2.5rem 0 .5rem}h3{font-size:1rem;margin:1.5rem 0 .25rem}
p{margin:.35rem 0}.soft{color:var(--soft)}
code,pre{font:.875rem/1.5 ui-monospace,monospace;overflow-wrap:anywhere}
pre{white-space:pre-wrap;background:var(--panel);padding:.75rem;border-radius:4px;margin:.5rem 0}
.status{font-weight:600;white-space:nowrap}.Passed{color:var(--pass)}.Failed{color:var(--fail)}.Blocked,.Skipped,.NotRun{color:var(--wait)}
.wide{overflow-x:auto}table{border-collapse:collapse;width:100%}
th,td{text-align:left;vertical-align:top;padding:.5rem .75rem .5rem 0;border-bottom:1px solid var(--line)}
th{font-weight:600;color:var(--soft)}
details{border-bottom:1px solid var(--line);padding:.6rem 0}summary{cursor:pointer}summary:focus-visible,a:focus-visible{outline:2px solid;outline-offset:2px}
a{color:inherit}dl{display:grid;grid-template-columns:max-content 1fr;gap:.25rem 1.25rem;margin:.5rem 0}dt{color:var(--soft)}dd{margin:0;overflow-wrap:anywhere}
";

fn badge(status: Status) -> String {
    let label = status.label();
    format!(
        "<span class=\"status {}\"><span aria-hidden=\"true\">{}</span> {label}</span>",
        label.replace(' ', ""),
        status.icon()
    )
}

fn step(report: &Report, step: &Step) -> String {
    let mut rows = String::new();
    let mut row =
        |name: &str, value: String| rows.push_str(&format!("<dt>{name}</dt><dd>{value}</dd>"));
    if let Some(expected) = &step.expected {
        row("Expected", escape(expected));
    }
    if let Some(code) = step.diagnostic_code {
        let code = serde_json::to_value(code).expect("plain enum");
        row("Diagnostic", format!("<code>{}</code>", escape(code.as_str().unwrap_or(""))));
    }
    if let (Some(tool), Some(version)) = (&step.tool, &step.tool_version) {
        row("Tool", format!("{} {}", escape(tool), escape(version)));
    }
    if !step.command.is_empty() {
        row("Command", format!("<code>{}</code>", escape(&step.command.join(" "))));
        row("Exit code", step.exit_code.map_or("none".into(), |code| code.to_string()));
        row("Duration", format!("{} ms", step.duration_ms));
    }
    let logs: Vec<String> = [&step.stdout_artifact, &step.stderr_artifact]
        .into_iter()
        .flatten()
        .filter_map(|id| report.artifacts.iter().find(|artifact| artifact.id == *id))
        .map(|artifact| {
            format!("<a href=\"{0}\">{0}</a> ({1} bytes)", escape(&artifact.path), artifact.bytes)
        })
        .collect();
    if !logs.is_empty() {
        row("Raw output", logs.join("<br>"));
    }
    let hint = step.hint.as_ref().map(|hint| format!("<p>{}</p>", prose(hint))).unwrap_or_default();
    let optional = if step.required { "" } else { " <span class=\"soft\">(optional)</span>" };
    format!(
        "<details{}><summary>{} {}{optional} <span class=\"soft\">{}</span></summary><pre>{}</pre>{hint}<dl>{rows}</dl></details>",
        if step.status == Status::Passed { "" } else { " open" },
        badge(step.status),
        escape(&step.title),
        step.layer.title(),
        escape(&step.summary)
    )
}

pub fn render(report: &Report) -> String {
    let mut body = format!(
        "<h1>Pruv Studio report</h1><p>{} <span class=\"soft\">{} run {}</span></p>",
        badge(report.status),
        escape(&report.kind),
        escape(&report.run_id)
    );
    let optional: Vec<_> = report
        .steps
        .iter()
        .filter(|step| !step.required && step.status != Status::Passed)
        .collect();
    if !optional.is_empty() {
        body.push_str(&format!("<p>{} optional step(s) did not pass. They are listed below and do not count towards the result.</p>", optional.len()));
    }
    let mut rows = String::new();
    let mut row =
        |name: &str, value: String| rows.push_str(&format!("<dt>{name}</dt><dd>{value}</dd>"));
    for (name, file) in [("Source", &report.source), ("Parameters", &report.parameters)] {
        if let Some(file) = file {
            row(
                name,
                format!("{}<br><code>sha256 {}</code>", escape(&file.path), escape(&file.sha256)),
            );
        }
    }
    row("Started", escape(&report.started_at));
    row("Finished", escape(report.finished_at.as_deref().unwrap_or("not finished")));
    row(
        "Environment",
        format!(
            "{} {}, Pruv Studio {}",
            escape(&report.environment.os),
            escape(&report.environment.arch),
            escape(&report.environment.pruvstudio_version)
        ),
    );
    row("Repeat with", format!("<code>{}</code>", escape(&report.reproduce.join(" "))));
    row("Cleanup", escape(&report.cleanup));
    body.push_str(&format!("<dl>{rows}</dl>"));

    body.push_str("<h2>Results</h2>");
    for item in report.steps.iter().filter(|item| item.scenario_id.is_none()) {
        body.push_str(&step(report, item));
    }
    for scenario in &report.scenarios {
        body.push_str(&format!(
            "<h3>{} {}</h3><p class=\"soft\">{} Upstream reference: <code>{}</code></p>",
            badge(scenario.status),
            escape(&scenario.title),
            escape(&scenario.purpose),
            escape(&scenario.provenance)
        ));
        for item in report
            .steps
            .iter()
            .filter(|item| item.scenario_id.as_ref() == Some(&scenario.scenario_id))
        {
            body.push_str(&step(report, item));
        }
    }

    body.push_str("<h2>What these results mean</h2><dl>");
    for layer in [Layer::Static, Layer::Formal, Layer::UpstreamNative, Layer::Live] {
        if report.steps.iter().any(|step| step.layer == layer) {
            body.push_str(&format!("<dt>{}</dt><dd>{}</dd>", layer.title(), layer.meaning()));
        }
    }
    body.push_str("</dl><p>This report is not a security audit and does not show that a contract is correct as a whole.</p>");

    body.push_str("<h2>Toolchain</h2><div class=\"wide\"><table><tr><th>Tool</th><th>Status</th><th>Version</th><th>Detail</th></tr>");
    for tool in &report.toolchain {
        let class = if tool.status == ToolStatus::Ready { "Passed" } else { "Blocked" };
        body.push_str(&format!(
            "<tr><td>{}</td><td class=\"status {class}\">{}</td><td>{}</td><td>{}{}</td></tr>",
            escape(&tool.name),
            tool.status.label(),
            escape(tool.version.as_deref().unwrap_or("")),
            escape(&tool.detail),
            tool.sha256
                .as_ref()
                .map(|hash| format!("<br><code>sha256 {}</code>", escape(hash)))
                .unwrap_or_default()
        ));
    }
    body.push_str("</table></div><h2>Artifacts</h2><div class=\"wide\"><table><tr><th>File</th><th>Kind</th><th>SHA-256</th></tr>");
    for artifact in &report.artifacts {
        body.push_str(&format!(
            "<tr><td><a href=\"{0}\">{0}</a></td><td>{1}{2}</td><td><code>{3}</code></td></tr>",
            escape(&artifact.path),
            escape(&artifact.kind),
            if artifact.redacted { ", redacted" } else { "" },
            escape(&artifact.sha256)
        ));
    }
    body.push_str("</table></div>");
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\"><title>{}: Pruv Studio report</title><style>{STYLE}</style></head><body><main>{body}</main></body></html>\n",
        report.status.label()
    )
}
