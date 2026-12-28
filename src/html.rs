//! Página HTML autocontenida con todos los POU y rungs del proyecto.

use std::fmt::Write;

use crate::model::*;
use crate::render::{esc, render_rung_svg, render_rung_svg_with_energy};
use crate::sim::Simulator;

pub const STYLE: &str = r#"
:root{
  --bg:#f4f5f7;--fg:#171923;--muted:#64748b;--card:#ffffff;--side:#f8fafc;
  --line:#e2e8f0;--wire:#1e293b;--accent:#2563eb;--accent-soft:rgba(37,99,235,.12);
  --on:#16a34a;--on-soft:rgba(22,163,74,.14);--warn:#b45309;--warnbg:#fef3c7;--danger:#dc2626;
  --nav-w:250px;--live-w:380px;--font-size:14px;--radius:10px;--pad:14px;
  --font-ui:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;
  --font-mono:ui-monospace,"Cascadia Code","JetBrains Mono",Menlo,Consolas,monospace;
  --wire-w:2px;--ladder-scale:1;
  --shadow:0 1px 2px rgba(15,23,42,.06),0 4px 14px rgba(15,23,42,.04);
}
@media (prefers-color-scheme:dark){
  :root:not([data-theme="light"]){
    --bg:#0d1117;--fg:#e6edf3;--muted:#8b949e;--card:#161b22;--side:#11161d;
    --line:#2b333d;--wire:#d0d7de;--accent:#3b82f6;--accent-soft:rgba(59,130,246,.16);
    --on:#22c55e;--on-soft:rgba(34,197,94,.16);--warn:#f59e0b;--warnbg:#33270d;--danger:#f87171;
    --shadow:0 1px 2px rgba(0,0,0,.35),0 6px 20px rgba(0,0,0,.22);
  }
}
:root[data-theme="dark"]{
  --bg:#0d1117;--fg:#e6edf3;--muted:#8b949e;--card:#161b22;--side:#11161d;
  --line:#2b333d;--wire:#d0d7de;--accent:#3b82f6;--accent-soft:rgba(59,130,246,.16);
  --on:#22c55e;--on-soft:rgba(34,197,94,.16);--warn:#f59e0b;--warnbg:#33270d;--danger:#f87171;
  --shadow:0 1px 2px rgba(0,0,0,.35),0 6px 20px rgba(0,0,0,.22);
}
:root[data-theme="light"]{
  --bg:#f4f5f7;--fg:#171923;--muted:#64748b;--card:#ffffff;--side:#f8fafc;
  --line:#e2e8f0;--wire:#1e293b;--accent:#2563eb;--accent-soft:rgba(37,99,235,.12);
  --on:#16a34a;--on-soft:rgba(22,163,74,.14);--warn:#b45309;--warnbg:#fef3c7;--danger:#dc2626;
  --shadow:0 1px 2px rgba(15,23,42,.06),0 4px 14px rgba(15,23,42,.04);
}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:var(--font-size)/1.5 var(--font-ui);
display:grid;grid-template-columns:var(--nav-w) 1fr;min-height:100vh}
nav{background:var(--side);border-right:1px solid var(--line);padding:16px;position:sticky;top:0;
height:100vh;overflow:auto;font-size:.9em}
nav h1{font-size:1.08em;margin:0 0 2px;letter-spacing:-.01em}
nav ul{list-style:none;margin:10px 0 0;padding:0}
nav li.pou{margin-top:14px;font-weight:600;color:var(--fg);font-size:.92em;
text-transform:uppercase;letter-spacing:.04em}
nav li.pou a{padding:4px 6px;display:block;border-radius:6px}
nav li.rg{padding-left:8px;font-weight:400;margin-top:1px}
nav li.rg a{display:block;padding:4px 8px;border-radius:6px;color:var(--muted);transition:background .12s,color .12s}
nav a{color:inherit;text-decoration:none}
nav a:hover{color:var(--accent);background:var(--accent-soft)}
main{padding:24px 28px;min-width:0}
main>h1{letter-spacing:-.02em;font-size:1.65em}
h2{margin:28px 0 6px;font-size:1.25em;letter-spacing:-.015em}
.meta,.muted{color:var(--muted);font-size:.88em}
article.rung{background:var(--card);border:1px solid var(--line);border-radius:var(--radius);
padding:var(--pad);margin:14px 0;box-shadow:var(--shadow);transition:border-color .15s}
article.rung:hover{border-color:color-mix(in srgb,var(--accent) 40%,var(--line))}
article.rung h3{margin:0 0 2px;font-size:1em;display:flex;align-items:center;gap:8px}
.cmt{margin:2px 0 10px;color:var(--muted);font-size:.88em}
.scroll{overflow-x:auto;padding:4px 0}
.rung-svg{display:block;color:var(--fg);transform-origin:left top;zoom:var(--ladder-scale)}
.rung-svg .w{stroke:var(--wire);stroke-width:var(--wire-w);fill:none;stroke-linecap:round}
.rung-svg .rail{stroke:var(--wire);stroke-width:calc(var(--wire-w) * 1.9);stroke-linecap:round}
.rung-svg .el{stroke:var(--wire);stroke-width:calc(var(--wire-w) * 1.2);fill:none;stroke-linecap:round}
.rung-svg .dot{fill:var(--wire)}
.rung-svg .blk{fill:var(--card);stroke:var(--wire);stroke-width:var(--wire-w)}
.rung-svg .blk.cmp{stroke:var(--accent)}
.rung-svg .blk.op{stroke:var(--accent);stroke-dasharray:5 3}
.rung-svg .blk.unknown{stroke:var(--warn);stroke-dasharray:3 3}
.rung-svg text{fill:var(--fg);font-family:var(--font-mono)}
.rung-svg .t{font-size:11px;font-weight:600}
.rung-svg .s{font-size:9.5px;fill:var(--muted)}
.rung-svg .pin{font-size:10px;font-weight:600}
.rung-svg .el-g:hover .el,.rung-svg .el-g:hover .blk{stroke:var(--accent)}
.rung-svg .el-g.energized .w,.rung-svg .el-g.energized .el,.rung-svg .el-g.energized .blk{stroke:var(--accent)}
details{margin-top:8px;font-size:.88em}
summary{cursor:pointer;color:var(--muted);user-select:none}
summary:hover{color:var(--fg)}
pre.il{margin:6px 0 0;padding:10px 12px;background:var(--bg);border:1px solid var(--line);border-radius:calc(var(--radius) * .7);overflow:auto;font-size:12px;font-family:var(--font-mono)}
.issues{margin:8px 0 0;padding:8px 12px;border-radius:calc(var(--radius) * .7);background:var(--warnbg);color:var(--warn);font-size:.88em;border:1px solid color-mix(in srgb,var(--warn) 35%,transparent)}
.issues ul{margin:4px 0 0;padding-left:18px}
table{border-collapse:separate;border-spacing:0;width:100%;font-size:.88em;background:var(--card);border:1px solid var(--line);border-radius:calc(var(--radius) * .8);overflow:hidden}
th,td{border-bottom:1px solid var(--line);padding:6px 10px;text-align:left}
tr:last-child td{border-bottom:0}
th{background:var(--side);font-weight:600;color:var(--muted);font-size:.85em;text-transform:uppercase;letter-spacing:.03em}
td.on{background:var(--accent);color:#fff;text-align:center}
td.na{color:var(--muted);text-align:center}
td.off{text-align:center;color:var(--muted)}
.chips{display:flex;flex-wrap:wrap;gap:6px;margin:10px 0 4px}
.chip{border:1px solid var(--line);border-radius:999px;padding:2px 10px;font-size:.8em;background:var(--card);color:var(--muted);font-family:var(--font-mono)}
code{font-family:var(--font-mono);font-size:.9em}
@media (max-width:820px){body{grid-template-columns:1fr}nav{position:static;height:auto}}
"#;

pub fn render_project_html(project: &Project, source: &str) -> String {
    render_project_html_inner(project, source, None)
}

/// Igual que [`render_project_html`], pero muestra una instantánea de energía
/// tomada del último scan del simulador.
pub fn render_project_html_with_sim(project: &Project, source: &str, sim: &Simulator) -> String {
    render_project_html_inner(project, source, Some(sim))
}

fn render_project_html_inner(project: &Project, source: &str, sim: Option<&Simulator>) -> String {
    let mut h = String::new();
    let title = if project.name.is_empty() { source } else { &project.name };

    let _ = write!(
        h,
        "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{} · ladder</title><style>{}</style></head><body>",
        esc(title),
        STYLE
    );

    // Navegación.
    h.push_str("<nav>");
    let _ = write!(h, "<h1>{}</h1><div class=\"meta\">{}</div>", esc(title), esc(source));
    if sim.is_some() {
        h.push_str(
            "<div class=\"meta\" style=\"margin:8px 0;padding:6px 8px;border:1px solid var(--muted);border-radius:6px\">\
             Instantánea del último scan del guion; para simular en vivo o editar usá <code>smbp-web</code>.</div>",
        );
    } else {
        h.push_str(
            "<div class=\"meta\" style=\"margin:8px 0;padding:6px 8px;border:1px solid var(--muted);border-radius:6px\">\
             Vista estática: no simula ni edita. Para simular o editar usá <code>smbp-web</code>.</div>",
        );
    }
    h.push_str("<ul>");
    for (pi, pou) in project.pous.iter().enumerate() {
        let _ = write!(
            h,
            "<li class=\"pou\"><a href=\"#pou-{pi}\">{}</a></li>",
            esc(&pou.name)
        );
        for rung in &pou.rungs {
            let label = if rung.name.is_empty() {
                format!("Rung {}", rung.index)
            } else {
                format!("{} · {}", rung.index, rung.name)
            };
            let _ = write!(
                h,
                "<li class=\"rg\"><a href=\"#pou-{pi}-rung-{}\">{}</a></li>",
                rung.index,
                esc(&label)
            );
        }
    }
    if !project.timers.is_empty() || !project.counters.is_empty() || !project.drums.is_empty() {
        h.push_str("<li class=\"pou\"><a href=\"#bloques\">Bloques de función</a></li>");
    }
    h.push_str("</ul></nav><main>");

    // Encabezado.
    let _ = write!(h, "<h1 style=\"margin:0\">{}</h1>", esc(title));
    let _ = write!(
        h,
        "<div class=\"meta\">{} POU · {} rungs{}</div>",
        project.pous.len(),
        project.rung_count(),
        project
            .version
            .as_ref()
            .map(|v| format!(" · formato {}", esc(v)))
            .unwrap_or_default()
    );
    h.push_str("<div class=\"chips\">");
    for (k, v) in project.element_counts() {
        let _ = write!(h, "<span class=\"chip\">{} × {}</span>", esc(&k), v);
    }
    h.push_str("</div>");

    // POU y rungs.
    for (pi, pou) in project.pous.iter().enumerate() {
        let _ = write!(
            h,
            "<section id=\"pou-{pi}\"><h2>{}</h2><div class=\"meta\">Sección {} · {} rungs</div>",
            esc(&pou.name),
            pou.section,
            pou.rungs.len()
        );
        for rung in &pou.rungs {
            write_rung(&mut h, project, pi, rung, sim);
        }
        h.push_str("</section>");
    }

    write_blocks(&mut h, project);
    h.push_str("</main></body></html>");
    h
}

fn write_rung(h: &mut String, project: &Project, pi: usize, rung: &Rung, sim: Option<&Simulator>) {
    let _ = write!(
        h,
        "<article class=\"rung\" id=\"pou-{pi}-rung-{}\"><h3>Rung {}{}{}</h3>",
        rung.index,
        rung.index,
        if rung.name.is_empty() { "" } else { " · " },
        esc(&rung.name)
    );
    if let Some(c) = &rung.comment {
        let _ = write!(h, "<div class=\"cmt\">{}</div>", esc(c));
    }
    h.push_str("<div class=\"scroll\">");
    if let Some(sim) = sim {
        if let Some(nodes) = sim.rung_nodes(pi, rung.index) {
            h.push_str(&render_rung_svg_with_energy(project, rung, nodes));
        } else {
            h.push_str(&render_rung_svg(project, rung));
        }
    } else {
        h.push_str(&render_rung_svg(project, rung));
    }
    h.push_str("</div>");

    let issues = rung.issues();
    if !issues.is_empty() {
        let _ = write!(
            h,
            "<div class=\"issues\">Conexiones sin cerrar ({}):<ul>",
            issues.len()
        );
        for i in &issues {
            let _ = write!(h, "<li>{}</li>", esc(&i.message));
        }
        h.push_str("</ul></div>");
    }

    if !rung.il.is_empty() {
        let _ = write!(
            h,
            "<details><summary>Lista de instrucciones ({} líneas)</summary><pre class=\"il\">",
            rung.il.len()
        );
        for l in &rung.il {
            h.push_str(&esc(&l.text));
            h.push('\n');
        }
        h.push_str("</pre></details>");
    }
    h.push_str("</article>");
}

fn write_blocks(h: &mut String, project: &Project) {
    if project.timers.is_empty() && project.counters.is_empty() && project.drums.is_empty() {
        return;
    }
    h.push_str("<section id=\"bloques\"><h2>Bloques de función</h2>");

    if !project.timers.is_empty() {
        h.push_str("<h3>Temporizadores</h3><table><tr><th>Dirección</th><th>Símbolo</th><th>Tipo</th><th>Preset</th><th>Base</th><th>Comentario</th></tr>");
        for t in &project.timers {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&t.address),
                esc(t.symbol.as_deref().unwrap_or("")),
                esc(&t.kind),
                t.preset.map(|p| p.to_string()).unwrap_or_default(),
                esc(&t.base.as_deref().map(base_label).unwrap_or_default()),
                esc(t.comment.as_deref().unwrap_or(""))
            );
        }
        h.push_str("</table>");
    }

    if !project.counters.is_empty() {
        h.push_str("<h3>Contadores</h3><table><tr><th>Dirección</th><th>Símbolo</th><th>Preset</th><th>Comentario</th></tr>");
        for c in &project.counters {
            let _ = write!(
                h,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&c.address),
                esc(c.symbol.as_deref().unwrap_or("")),
                c.preset.map(|p| p.to_string()).unwrap_or_default(),
                esc(c.comment.as_deref().unwrap_or(""))
            );
        }
        h.push_str("</table>");
    }

    for d in &project.drums {
        let _ = write!(
            h,
            "<h3>Tambor {}{}</h3><div class=\"cmt\">{}</div>",
            esc(&d.address),
            d.symbol
                .as_ref()
                .map(|s| format!(" · {}", esc(s)))
                .unwrap_or_default(),
            esc(d.comment.as_deref().unwrap_or(""))
        );
        let n = d.bits.iter().map(|b| b.steps.len()).max().unwrap_or(0);
        h.push_str("<table><tr><th>Salida</th>");
        for i in 0..n {
            let _ = write!(h, "<th>Paso {i}</th>");
        }
        h.push_str("</tr>");
        for b in &d.bits {
            let _ = write!(
                h,
                "<tr><td>{}</td>",
                esc(b.output.as_deref().unwrap_or("(sin salida)"))
            );
            for st in &b.steps {
                match st {
                    StepState::On => h.push_str("<td class=\"on\">●</td>"),
                    StepState::Off => h.push_str("<td class=\"off\">·</td>"),
                    StepState::Unavailable => h.push_str("<td class=\"na\">–</td>"),
                }
            }
            h.push_str("</tr>");
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");
}
