//! Dibujo de un rung como SVG.
//!
//! El SVG usa clases CSS (`w`, `el`, `blk`, `t`, `s`, `pin`, `dot`, `rail`);
//! los estilos están en [`crate::html::STYLE`] para que respondan al modo
//! claro/oscuro de la página.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;

use crate::model::*;

pub const CELL_W: f64 = 96.0;
pub const CELL_H: f64 = 64.0;
pub const PAD_L: f64 = 24.0;
const PAD_R: f64 = 24.0;
pub const PAD_T: f64 = 12.0;
const PAD_B: f64 = 8.0;

/// Borde izquierdo de la columna `col`.
fn x_at(col: usize) -> f64 {
    PAD_L + col as f64 * CELL_W
}

/// Altura del cable de la fila `row`.
fn y_at(row: usize) -> f64 {
    PAD_T + row as f64 * CELL_H + CELL_H / 2.0
}

pub fn esc(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for ch in t.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(ch),
        }
    }
    o
}

fn trunc(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        t.to_string()
    } else {
        let mut s: String = t.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn line(s: &mut String, x1: f64, y1: f64, x2: f64, y2: f64, class: &str) {
    let _ = write!(
        s,
        r#"<line class="{class}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"/>"#
    );
}

fn text(s: &mut String, x: f64, y: f64, class: &str, anchor: &str, content: &str) {
    let _ = write!(
        s,
        r#"<text class="{class}" x="{x}" y="{y}" text-anchor="{anchor}">{}</text>"#,
        esc(content)
    );
}

fn tooltip(e: &Element) -> String {
    let mut parts = vec![format!(
        "{} (fila {}, columna {})",
        e.kind.xml_name(),
        e.row,
        e.col
    )];
    if let Some(d) = &e.descriptor {
        parts.push(d.clone());
    }
    if let Some(x) = &e.expression {
        parts.push(x.clone());
    }
    if let Some(sy) = &e.symbol {
        parts.push(format!("Símbolo: {sy}"));
    }
    if let Some(c) = &e.comment {
        parts.push(c.clone());
    }
    parts.join("\n")
}

/// Operando arriba del elemento y símbolo abajo.
fn labels(s: &mut String, xm: f64, yc: f64, e: &Element) {
    if let Some(d) = &e.descriptor {
        text(s, xm, yc - 17.0, "t", "middle", &trunc(d, 14));
    }
    if let Some(sy) = &e.symbol {
        text(s, xm, yc + 28.0, "s", "middle", &trunc(sy, 15));
    }
}

/// Dibuja un rung completo y devuelve el `<svg>`.
pub fn render_rung_svg(project: &Project, rung: &Rung) -> String {
    render_rung_svg_inner(project, rung, None)
}

/// Renderiza el rung y marca los elementos cuyo nodo de salida tuvo energía en el último scan.
pub fn render_rung_svg_with_energy(
    project: &Project,
    rung: &Rung,
    nodes: &HashMap<(usize, usize), bool>,
) -> String {
    render_rung_svg_inner(project, rung, Some(nodes))
}

fn render_rung_svg_inner(
    project: &Project,
    rung: &Rung,
    energy: Option<&HashMap<(usize, usize), bool>>,
) -> String {
    let cols = rung.cols();
    let rows = rung.rows();
    let width = PAD_L + PAD_R + cols as f64 * CELL_W;
    let height = PAD_T + PAD_B + rows as f64 * CELL_H;

    let mut s = String::new();
    let _ = write!(
        s,
        r#"<svg class="rung-svg" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" data-cell-w="{CELL_W}" data-cell-h="{CELL_H}" data-pad-l="{PAD_L}" data-pad-t="{PAD_T}" role="img" aria-label="Rung {}">"#,
        rung.index
    );

    // Rieles.
    let top = PAD_T;
    let bottom = PAD_T + rows as f64 * CELL_H;
    line(&mut s, x_at(0), top, x_at(0), bottom, "rail");
    line(&mut s, x_at(cols), top, x_at(cols), bottom, "rail");

    // Índices auxiliares.
    let mut by_out: HashMap<(usize, usize), &Element> = HashMap::new();
    let mut by_anchor: HashMap<(usize, usize), &Element> = HashMap::new();
    for e in &rung.elements {
        by_out.insert((e.row, e.out_col()), e);
        by_anchor.insert((e.row, e.col), e);
    }

    // Tramos verticales: (fila, columna de salida) = tramo entre `fila` y `fila + 1`.
    let mut vsegs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for e in &rung.elements {
        let oc = e.out_col();
        if e.conn.down {
            vsegs.insert((e.row, oc));
        }
        if e.conn.up && e.row > 0 {
            vsegs.insert((e.row - 1, oc));
        }
    }
    for &(r, oc) in &vsegs {
        let x = x_at(oc + 1);
        line(&mut s, x, y_at(r), x, y_at(r + 1), "w");
    }

    for e in &rung.elements {
        let is_on = energy
            .and_then(|m| m.get(&(e.row, e.out_col())))
            .copied()
            .unwrap_or(false);
        draw_element(&mut s, project, e, &by_out, &by_anchor, is_on);
    }

    // Puntos de unión: nodos donde se juntan 3 o más ramas.
    let mut nodes: BTreeSet<(usize, usize)> = BTreeSet::new();
    for &(r, oc) in &vsegs {
        nodes.insert((r, oc));
        nodes.insert((r + 1, oc));
    }
    for &(r, oc) in &nodes {
        let mut degree = 0;
        if r > 0 && vsegs.contains(&(r - 1, oc)) {
            degree += 1;
        }
        if vsegs.contains(&(r, oc)) {
            degree += 1;
        }
        if let Some(e) = by_out.get(&(r, oc)) {
            if e.kind != ElementKind::VerticalLine || e.conn.left {
                degree += 1;
            }
            if e.conn.right {
                degree += 1;
            }
        } else if by_anchor
            .get(&(r, oc + 1))
            .map(|n| n.conn.left)
            .unwrap_or(false)
        {
            degree += 1;
        }
        if degree >= 3 {
            let _ = write!(
                s,
                r#"<circle class="dot" cx="{}" cy="{}" r="3.5"/>"#,
                x_at(oc + 1),
                y_at(r)
            );
        }
    }

    s.push_str("</svg>");
    s
}

fn draw_element(
    s: &mut String,
    project: &Project,
    e: &Element,
    by_out: &HashMap<(usize, usize), &Element>,
    by_anchor: &HashMap<(usize, usize), &Element>,
    energized: bool,
) {
    let w = e.kind.width();
    let x0 = x_at(e.col);
    let x1 = x_at(e.col + w);
    let xm = (x0 + x1) / 2.0;
    let yc = y_at(e.row);
    let right_out = e.conn.right || e.conn.up || e.conn.down;
    let cls = if energized { "el-g energized" } else { "el-g" };

    let _ = write!(
        s,
        r#"<g class="{cls}" data-kind="{}" data-row="{}" data-col="{}"><title>{}</title>"#,
        esc(e.kind.xml_name()),
        e.row,
        e.col,
        esc(&tooltip(e))
    );

    match &e.kind {
        ElementKind::Line => {
            if e.conn.left || e.conn.right {
                line(s, x0, yc, x1, yc, "w");
            }
        }
        ElementKind::VerticalLine => {
            // El tramo vertical se dibuja aparte; acá sólo un cable si entra por la izquierda.
            if e.conn.left {
                line(s, x0, yc, x1, yc, "w");
            }
        }
        k if k.is_contact() => {
            if e.conn.left {
                line(s, x0, yc, xm - 9.0, yc, "w");
            }
            if right_out {
                line(s, xm + 9.0, yc, x1, yc, "w");
            }
            line(s, xm - 9.0, yc - 12.0, xm - 9.0, yc + 12.0, "el");
            line(s, xm + 9.0, yc - 12.0, xm + 9.0, yc + 12.0, "el");
            match k {
                ElementKind::NegatedContact => {
                    line(s, xm - 7.0, yc + 10.0, xm + 7.0, yc - 10.0, "el")
                }
                ElementKind::RisingEdge => text(s, xm, yc + 4.0, "pin", "middle", "P"),
                ElementKind::FallingEdge => text(s, xm, yc + 4.0, "pin", "middle", "N"),
                _ => {}
            }
            labels(s, xm, yc, e);
        }
        k if k.is_coil() => {
            if e.conn.left {
                line(s, x0, yc, xm - 12.0, yc, "w");
            }
            if e.conn.right {
                line(s, xm + 12.0, yc, x1, yc, "w");
            }
            let _ = write!(
                s,
                r#"<circle class="el" cx="{xm}" cy="{yc}" r="12"/>"#
            );
            let mark = match k {
                ElementKind::SetCoil => "S",
                ElementKind::ResetCoil => "R",
                ElementKind::NegatedCoil => "/",
                _ => "",
            };
            if !mark.is_empty() {
                text(s, xm, yc + 4.0, "pin", "middle", mark);
            }
            labels(s, xm, yc, e);
        }
        ElementKind::Comparison | ElementKind::Operation => {
            let class = if e.kind == ElementKind::Comparison {
                "blk cmp"
            } else {
                "blk op"
            };
            let bx0 = x0 + 10.0;
            let bx1 = x1 - 10.0;
            if e.conn.left {
                line(s, x0, yc, bx0, yc, "w");
            }
            if e.kind == ElementKind::Comparison && right_out {
                line(s, bx1, yc, x1, yc, "w");
            }
            let _ = write!(
                s,
                r#"<rect class="{class}" x="{bx0}" y="{}" width="{}" height="30" rx="3"/>"#,
                yc - 15.0,
                bx1 - bx0
            );
            if let Some(x) = &e.expression {
                text(s, xm, yc + 4.0, "t", "middle", &trunc(x, 26));
            }
        }
        ElementKind::Timer | ElementKind::Counter | ElementKind::Drum => {
            draw_block(s, project, e, by_out, by_anchor);
        }
        ElementKind::Other(name) => {
            if e.conn.left {
                line(s, x0, yc, x0 + 10.0, yc, "w");
            }
            if right_out {
                line(s, x1 - 10.0, yc, x1, yc, "w");
            }
            let _ = write!(
                s,
                r#"<rect class="blk unknown" x="{}" y="{}" width="{}" height="28" rx="3"/>"#,
                x0 + 10.0,
                yc - 14.0,
                CELL_W - 20.0
            );
            text(s, xm, yc + 4.0, "s", "middle", &trunc(name, 14));
        }
        _ => {}
    }
    s.push_str("</g>");
}

fn draw_block(
    s: &mut String,
    project: &Project,
    e: &Element,
    by_out: &HashMap<(usize, usize), &Element>,
    by_anchor: &HashMap<(usize, usize), &Element>,
) {
    let h = e.kind.height();
    let x0 = x_at(e.col);
    let x1 = x_at(e.col + 2);
    let xm = (x0 + x1) / 2.0;
    let bx0 = x0 + 16.0;
    let bx1 = x1 - 16.0;
    let top = y_at(e.row) - 20.0;
    let bottom = y_at(e.row + h - 1) + 20.0;

    let _ = write!(
        s,
        r#"<rect class="blk" x="{bx0}" y="{top}" width="{}" height="{}" rx="4"/>"#,
        bx1 - bx0,
        bottom - top
    );

    // Título, datos de configuración y símbolo, centrados.
    let mut ty = top + 14.0;
    if let Some(d) = &e.descriptor {
        text(s, xm, ty, "t", "middle", d);
        ty += 13.0;
    }
    for info in block_info(project, e) {
        text(s, xm, ty, "s", "middle", &trunc(&info, 22));
        ty += 12.0;
    }
    if let Some(sy) = &e.symbol {
        text(s, xm, ty, "s", "middle", &trunc(sy, 22));
    }

    // Pines de entrada (izquierda) y salida (derecha).
    for (k, name) in e.kind.input_pins().iter().enumerate() {
        let y = y_at(e.row + k);
        // Se conecta si el elemento de la izquierda, en la fila de este pin, sale hacia acá
        // (o es un bloque: en rungs MULTIFB puede omitir `Right`).
        let connected = e.col > 0
            && by_out
                .get(&(e.row + k, e.col - 1))
                .map(|n| n.conn.right || n.kind.is_block())
                .unwrap_or(false);
        if connected {
            line(s, x0, y, bx0, y, "w");
        }
        text(s, bx0 + 6.0, y + 3.5, "pin", "start", name);
    }
    for (k, name) in e.kind.output_pins().iter().enumerate() {
        let y = y_at(e.row + k);
        let connected = by_anchor
            .get(&(e.row + k, e.col + 2))
            .map(|n| n.conn.left)
            .unwrap_or(false);
        if connected {
            line(s, bx1, y, x1, y, "w");
        }
        text(s, bx1 - 6.0, y + 3.5, "pin", "end", name);
    }
}

fn block_info(project: &Project, e: &Element) -> Vec<String> {
    let addr = match &e.descriptor {
        Some(a) => a.as_str(),
        None => return vec![],
    };
    match e.kind {
        ElementKind::Timer => match project.timer(addr) {
            Some(t) => {
                let mut v = vec![t.kind.clone()];
                let mut p = Vec::new();
                if let Some(pr) = t.preset {
                    p.push(format!("Pr: {pr}"));
                }
                if let Some(b) = &t.base {
                    p.push(format!("Base: {}", base_label(b)));
                }
                if !p.is_empty() {
                    v.push(p.join(" · "));
                }
                v
            }
            None => vec![],
        },
        ElementKind::Counter => match project.counter(addr).and_then(|c| c.preset) {
            Some(p) => vec![format!("Pr: {p}")],
            None => vec![],
        },
        ElementKind::Drum => match project.drum(addr).and_then(|d| d.steps_number) {
            Some(n) => vec![format!("Pasos: {n}")],
            None => vec![],
        },
        _ => vec![],
    }
}
