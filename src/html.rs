//! Página HTML autocontenida con todos los POU y rungs del proyecto.

use std::fmt::Write;

use crate::model::*;
use crate::render::{esc, render_rung_svg};

pub const STYLE: &str = r#"
:root{--bg:#fafaf9;--fg:#1c1917;--muted:#78716c;--card:#ffffff;--line:#d6d3d1;--wire:#1c1917;
--accent:#2563eb;--warn:#b45309;--warnbg:#fef3c7;--side:#f5f5f4}
@media (prefers-color-scheme:dark){:root{--bg:#14120f;--fg:#e7e5e4;--muted:#a8a29e;--card:#1c1917;
--line:#44403c;--wire:#e7e5e4;--accent:#60a5fa;--warn:#fbbf24;--warnbg:#3b2f0b;--side:#1a1816}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif;
display:grid;grid-template-columns:280px 1fr;min-height:100vh}
nav{background:var(--side);border-right:1px solid var(--line);padding:16px;position:sticky;top:0;
height:100vh;overflow:auto;font-size:13px}
nav h1{font-size:15px;margin:0 0 4px}
nav ul{list-style:none;margin:0;padding:0}
nav li.pou{margin-top:12px;font-weight:600}
nav li.rg{padding-left:12px;font-weight:400}
nav a{color:inherit;text-decoration:none}
nav a:hover{color:var(--accent)}
main{padding:24px 28px;min-width:0}
h2{margin:36px 0 4px;font-size:20px}
.meta,.muted{color:var(--muted);font-size:13px}
article.rung{background:var(--card);border:1px solid var(--line);border-radius:8px;padding:12px 14px;margin:14px 0}
article.rung h3{margin:0;font-size:15px}
.cmt{margin:2px 0 8px;color:var(--muted);font-size:13px}
.scroll{overflow-x:auto}
.rung-svg{display:block;color:var(--fg)}
.rung-svg .w{stroke:var(--wire);stroke-width:2;fill:none}
.rung-svg .rail{stroke:var(--wire);stroke-width:4}
.rung-svg .el{stroke:var(--wire);stroke-width:2.5;fill:none}
.rung-svg .dot{fill:var(--wire)}
.rung-svg .blk{fill:var(--card);stroke:var(--wire);stroke-width:2}
.rung-svg .blk.cmp{stroke:var(--accent)}
.rung-svg .blk.op{stroke:var(--accent);stroke-dasharray:5 3}
.rung-svg .blk.unknown{stroke:var(--warn);stroke-dasharray:3 3}
.rung-svg text{fill:var(--fg);font-family:ui-monospace,Menlo,Consolas,monospace}
.rung-svg .t{font-size:11px;font-weight:600}
.rung-svg .s{font-size:9.5px;fill:var(--muted)}
.rung-svg .pin{font-size:10px;font-weight:600}
.rung-svg .el-g:hover .el,.rung-svg .el-g:hover .blk{stroke:var(--accent)}
details{margin-top:6px;font-size:13px}
summary{cursor:pointer;color:var(--muted)}
pre.il{margin:6px 0 0;padding:8px 10px;background:var(--bg);border-radius:6px;overflow:auto;font-size:12px}
.issues{margin:8px 0 0;padding:8px 10px;border-radius:6px;background:var(--warnbg);color:var(--warn);font-size:13px}
.issues ul{margin:4px 0 0;padding-left:18px}
table{border-collapse:collapse;width:100%;font-size:13px;background:var(--card)}
th,td{border:1px solid var(--line);padding:4px 8px;text-align:left}
th{background:var(--side)}
td.on{background:var(--accent);color:#fff;text-align:center}
td.na{color:var(--muted);text-align:center}
td.off{text-align:center;color:var(--muted)}
.chips{display:flex;flex-wrap:wrap;gap:6px;margin:8px 0}
.chip{border:1px solid var(--line);border-radius:999px;padding:1px 10px;font-size:12px;background:var(--card)}
@media (max-width:820px){body{grid-template-columns:1fr}nav{position:static;height:auto}}
"#;

pub fn render_project_html(project: &Project, source: &str) -> String {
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
    h.push_str(
        "<div class=\"meta\" style=\"margin:8px 0;padding:6px 8px;border:1px solid var(--muted);border-radius:6px\">\
         Vista estática: no simula ni edita. Para simular o editar usá <code>smbp-web</code>.</div>",
    );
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
            write_rung(&mut h, project, pi, rung);
        }
        h.push_str("</section>");
    }

    write_blocks(&mut h, project);
    h.push_str("</main></body></html>");
    h
}

fn write_rung(h: &mut String, project: &Project, pi: usize, rung: &Rung) {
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
    h.push_str(&render_rung_svg(project, rung));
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
