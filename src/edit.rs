//! Edición del ladder directamente sobre el texto XML del `.smbp`.
//!
//! No se reescribe el archivo entero: cada operación localiza el elemento con los rangos de
//! bytes de `roxmltree` y cambia sólo ese trozo de texto. Así la configuración de hardware,
//! los temporizadores, los contadores y todo lo que este programa no entiende quedan tal cual.
//!
//! Limitaciones conocidas:
//! - Temporizadores, contadores y tambores se crean junto con su entrada en la configuración
//!   (`Timers`, `Counters`, `Drums`); si el archivo ya trae una entrada del mismo tipo se copia
//!   su formato, si no se arma una mínima que **no se probó** en Machine Expert Basic. Al borrar
//!   el bloque del ladder su configuración queda en el proyecto.
//! - Las instrucciones IL guardadas en cada rung **no se regeneran**: pueden quedar
//!   desactualizadas respecto del dibujo hasta que Machine Expert Basic las recalcule.

use std::ops::Range;

use roxmltree::{Document, Node};

use crate::model::{Connections, ElementKind};
use crate::parser::parse_str;

/// Tipos que se pueden crear.
pub const PLACEABLE: &[&str] = &[
    "Line",
    "VerticalLine",
    "NormalContact",
    "NegatedContact",
    "RisingEdge",
    "FallingEdge",
    "Coil",
    "NegatedCoil",
    "SetCoil",
    "ResetCoil",
    "Comparison",
    "Operation",
    "Timer",
    "Counter",
    "Drum",
];

const COLS: usize = 11;
const MAX_ROWS: usize = 32;

#[derive(Debug, Clone)]
pub enum Op {
    Place {
        pou: usize,
        rung: usize,
        row: usize,
        col: usize,
        kind: String,
        descriptor: Option<String>,
        expression: Option<String>,
    },
    Delete { pou: usize, rung: usize, row: usize, col: usize },
    Set {
        pou: usize,
        rung: usize,
        row: usize,
        col: usize,
        descriptor: Option<String>,
        expression: Option<String>,
        left: Option<bool>,
        right: Option<bool>,
    },
    /// Alterna el conector vertical entre la fila `row` y la de abajo, en la columna de salida
    /// del elemento que cubre la celda (`row`, `col`).
    VLink { pou: usize, rung: usize, row: usize, col: usize },
    AddRung { pou: usize },
    DelRung { pou: usize, rung: usize },
    /// Preset, base de tiempo y tipo de un temporizador `%TMn` o contador `%Cn`.
    BlockCfg {
        address: String,
        preset: Option<u32>,
        base: Option<String>,
        ttype: Option<String>,
    },
    /// Tambor `%DRn`: cantidad de pasos, salida de un bit y marca de un paso.
    DrumCfg {
        address: String,
        steps: Option<usize>,
        bit: Option<usize>,
        output: Option<String>,
        step: Option<usize>,
        on: Option<bool>,
    },
}

/// Aplica la operación y devuelve el XML nuevo (ya comprobado: se puede volver a leer).
pub fn apply(xml: &str, op: &Op) -> Result<String, String> {
    let out = match op {
        Op::Place { pou, rung, row, col, kind, descriptor, expression } => place(
            xml,
            (*pou, *rung),
            (*row, *col),
            kind,
            descriptor.as_deref(),
            expression.as_deref(),
        )?,
        Op::Delete { pou, rung, row, col } => delete(xml, (*pou, *rung), (*row, *col))?,
        Op::Set { pou, rung, row, col, descriptor, expression, left, right } => set(
            xml,
            (*pou, *rung),
            (*row, *col),
            descriptor.as_deref(),
            expression.as_deref(),
            *left,
            *right,
        )?,
        Op::VLink { pou, rung, row, col } => vlink(xml, (*pou, *rung), (*row, *col))?,
        Op::AddRung { pou } => add_rung(xml, *pou)?,
        Op::DelRung { pou, rung } => del_rung(xml, *pou, *rung)?,
        Op::BlockCfg { address, preset, base, ttype } => {
            block_cfg(xml, address, *preset, base.as_deref(), ttype.as_deref())?
        }
        Op::DrumCfg { address, steps, bit, output, step, on } => {
            drum_cfg(xml, address, *steps, *bit, output.as_deref(), *step, *on)?
        }
    };
    parse_str(&out).map_err(|e| format!("el resultado no se puede leer: {e}"))?;
    Ok(out)
}

// --- XML: localizar --------------------------------------------------------

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn named<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn pou_node<'a, 'i>(doc: &'a Document<'i>, pou: usize) -> Result<Node<'a, 'i>, String> {
    let sc = child(doc.root_element(), "SoftwareConfiguration").ok_or("falta SoftwareConfiguration")?;
    let pous = child(sc, "Pous").ok_or("falta Pous")?;
    named(pous, "ProgramOrganizationUnits")
        .nth(pou)
        .ok_or_else(|| format!("no existe el POU {pou}"))
}

fn rung_node<'a, 'i>(doc: &'a Document<'i>, pou: usize, rung: usize) -> Result<Node<'a, 'i>, String> {
    let p = pou_node(doc, pou)?;
    let rs = child(p, "Rungs").ok_or("el POU no tiene rungs")?;
    named(rs, "RungEntity")
        .nth(rung)
        .ok_or_else(|| format!("no existe el rung {rung} del POU {pou}"))
}

struct Ent {
    range: Range<usize>,
    kind: String,
    row: usize,
    col: usize,
    conn: Connections,
}

impl Ent {
    fn width(&self) -> usize {
        ElementKind::from_xml(&self.kind).width()
    }
    fn height(&self) -> usize {
        ElementKind::from_xml(&self.kind).height()
    }
    fn out_col(&self) -> usize {
        self.col + self.width() - 1
    }
}

fn ents(rung: Node) -> Vec<Ent> {
    let Some(le) = child(rung, "LadderElements") else { return vec![] };
    named(le, "LadderEntity")
        .filter_map(|n| {
            let t = |name: &str| {
                child(n, name).and_then(|c| c.text()).map(|s| s.trim().to_string())
            };
            Some(Ent {
                range: n.range(),
                kind: t("ElementType")?,
                row: t("Row")?.parse().ok()?,
                col: t("Column")?.parse().ok()?,
                conn: t("ChosenConnection").map(|s| Connections::parse(&s)).unwrap_or_default(),
            })
        })
        .collect()
}

// --- XML: texto ------------------------------------------------------------

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn splice(text: &str, r: Range<usize>, new: &str) -> String {
    format!("{}{}{}", &text[..r.start], new, &text[r.end..])
}

/// Quita el elemento y la sangría que lo precede, para no dejar líneas en blanco.
fn remove_range(text: &str, r: Range<usize>) -> String {
    let before = &text[..r.start];
    let trimmed = before.trim_end_matches([' ', '\t']);
    let start = match trimmed.strip_suffix("\r\n") {
        Some(s) => s.len(),
        None => match trimmed.strip_suffix('\n') {
            Some(s) => s.len(),
            None => trimmed.len(),
        },
    };
    splice(text, start..r.end, "")
}

fn find_tag(t: &str, tag: &str) -> Option<(usize, usize)> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(s) = t.find(&open) {
        if let Some(e) = t[s..].find(&close) {
            return Some((s, s + e + close.len()));
        }
    }
    for sc in [format!("<{tag} />"), format!("<{tag}/>")] {
        if let Some(s) = t.find(&sc) {
            return Some((s, s + sc.len()));
        }
    }
    None
}

/// Con `Some`, deja `<tag>valor</tag>` (lo agrega si falta); con `None`, lo vacía si existe.
fn set_tag(t: &str, tag: &str, v: Option<&str>) -> String {
    let rep = match v {
        Some(x) => format!("<{tag}>{}</{tag}>", esc(x)),
        None => format!("<{tag} />"),
    };
    match find_tag(t, tag) {
        Some((s, e)) => splice(t, s..e, &rep),
        None if v.is_some() => match t.rfind("</LadderEntity>") {
            Some(p) => splice(t, p..p, &rep),
            None => t.to_string(),
        },
        None => t.to_string(),
    }
}

/// Reemplaza el contenido de `<tag>` por texto XML ya armado (vacío -> `<tag />`).
fn set_raw(t: &str, tag: &str, inner: &str) -> String {
    let rep = if inner.is_empty() { format!("<{tag} />") } else { format!("<{tag}>{inner}</{tag}>") };
    match find_tag(t, tag) {
        Some((s, e)) => splice(t, s..e, &rep),
        None => t.to_string(),
    }
}

fn conn_text(c: Connections) -> String {
    let mut v = Vec::new();
    if c.down {
        v.push("Down");
    }
    if c.left {
        v.push("Left");
    }
    if c.right {
        v.push("Right");
    }
    if c.up {
        v.push("Up");
    }
    if v.is_empty() { "None".into() } else { v.join(", ") }
}

fn default_conn(kind: &str) -> Connections {
    let both = Connections { left: true, right: true, up: false, down: false };
    match kind {
        "VerticalLine" => Connections::default(),
        "Coil" | "NegatedCoil" | "SetCoil" | "ResetCoil" | "Operation" => {
            Connections { left: true, ..Connections::default() }
        }
        _ => both,
    }
}

fn expr_tag(kind: &str) -> Option<&'static str> {
    match kind {
        "Comparison" => Some("ComparisonExpression"),
        "Operation" => Some("OperationExpression"),
        _ => None,
    }
}

fn minimal_entity(kind: &str) -> String {
    format!(
        "<LadderEntity><ElementType>{kind}</ElementType><Descriptor /><Comment /><Symbol />\
         <Row>0</Row><Column>0</Column><ChosenConnection>None</ChosenConnection></LadderEntity>"
    )
}

fn make_entity(
    template: Option<&str>,
    kind: &str,
    (row, col): (usize, usize),
    conn: Connections,
    descriptor: Option<&str>,
    expression: Option<&str>,
) -> String {
    let mut t = template.map(str::to_string).unwrap_or_else(|| minimal_entity(kind));
    t = set_tag(&t, "ElementType", Some(kind));
    t = set_tag(&t, "Row", Some(&row.to_string()));
    t = set_tag(&t, "Column", Some(&col.to_string()));
    t = set_tag(&t, "ChosenConnection", Some(&conn_text(conn)));
    t = set_tag(&t, "Descriptor", descriptor.filter(|d| !d.is_empty()));
    t = set_tag(&t, "Symbol", None);
    t = set_tag(&t, "Comment", None);
    if let Some(tag) = expr_tag(kind) {
        t = set_tag(&t, tag, expression.filter(|d| !d.is_empty()));
    }
    t
}

/// Primer elemento del archivo del mismo tipo, para copiar su formato exacto.
fn template_for(xml: &str, doc: &Document, kind: &str) -> Option<String> {
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "LadderEntity")
        .find(|n| {
            child(*n, "ElementType").and_then(|c| c.text()).map(str::trim) == Some(kind)
        })
        .map(|n| xml[n.range()].to_string())
}

/// Inserta una entidad al final de `<LadderElements>`.
fn insert_entity(xml: &str, rung: Node, entity: &str) -> Result<String, String> {
    let le = child(rung, "LadderElements").ok_or("el rung no tiene LadderElements")?;
    let r = le.range();
    let txt = &xml[r.clone()];
    if txt.ends_with("/>") {
        Ok(splice(xml, r, &format!("<LadderElements>{entity}</LadderElements>")))
    } else {
        let close = r.end - "</LadderElements>".len();
        Ok(splice(xml, close..close, entity))
    }
}

// --- operaciones -----------------------------------------------------------

fn place(
    xml: &str,
    (pou, rung): (usize, usize),
    (row, col): (usize, usize),
    kind: &str,
    descriptor: Option<&str>,
    expression: Option<&str>,
) -> Result<String, String> {
    if !PLACEABLE.contains(&kind) {
        return Err(format!("todavía no se puede crear «{kind}» desde acá"));
    }
    let block_addr: Option<String> = match fb_spec(kind) {
        Some(spec) => {
            let doc = Document::parse(xml).map_err(|e| e.to_string())?;
            let a = match descriptor.map(str::trim).filter(|d| !d.is_empty()) {
                Some(a) => a.to_uppercase(),
                None => format!("{}{}", spec.prefix, next_free(&doc, kind, &spec)?),
            };
            if fb_index(&spec, &a).is_none() {
                return Err(format!(
                    "la dirección de un {kind} es {}0 a {}{} (por ejemplo {}0)",
                    spec.prefix, spec.prefix, spec.max, spec.prefix
                ));
            }
            Some(a)
        }
        None => None,
    };
    let descriptor = block_addr.as_deref().or(descriptor);
    let k = ElementKind::from_xml(kind);
    let (w, h) = (k.width(), k.height());
    if expr_tag(kind).is_some() {
        if expression.map(str::trim).unwrap_or("").is_empty() {
            return Err(format!("«{kind}» necesita una expresión (por ejemplo %MW0 > 5)"));
        }
    } else if kind != "Line" && kind != "VerticalLine" && descriptor.map(str::trim).unwrap_or("").is_empty() {
        return Err(format!("«{kind}» necesita una dirección (por ejemplo %I0.0)"));
    }
    if col + w > COLS {
        return Err(format!("no entra: «{kind}» ocupa {w} columnas y la grilla tiene {COLS}"));
    }
    if row >= MAX_ROWS {
        return Err("fila fuera de rango".into());
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    let mut keep = Connections::default();
    let mut replace: Option<Range<usize>> = None;
    // Cables sueltos que quedan debajo de un bloque ancho: se absorben (el bloque los reemplaza).
    let mut absorb: Vec<Range<usize>> = Vec::new();
    for e in ents(rn) {
        let overlap = e.row < row + h && row < e.row + e.height() && e.col < col + w && col < e.col + e.width();
        if !overlap {
            continue;
        }
        if e.row == row && e.col == col {
            keep = Connections { up: e.conn.up, down: e.conn.down, ..Connections::default() };
            replace = Some(e.range.clone());
        } else if e.kind == "Line" && !e.conn.up && !e.conn.down && (w > 1 || h > 1) {
            absorb.push(e.range.clone());
        } else {
            return Err(format!("la celda ({row}, {col}) está ocupada por otro elemento"));
        }
    }
    if !absorb.is_empty() {
        absorb.sort_by(|a, b| b.start.cmp(&a.start));
        let mut x = xml.to_string();
        for r in absorb {
            x = remove_range(&x, r);
        }
        return place(&x, (pou, rung), (row, col), kind, descriptor, expression);
    }
    let mut conn = default_conn(kind);
    conn.up = keep.up;
    conn.down = keep.down;
    if let Some(a) = &block_addr {
        let dup = doc.descendants().any(|n| {
            n.is_element()
                && n.tag_name().name() == "LadderEntity"
                && child(n, "ElementType").and_then(|c| c.text()).map(str::trim) == Some(kind)
                && child(n, "Descriptor").and_then(|c| c.text()).map(|t| t.trim().to_uppercase()).as_deref() == Some(a.as_str())
                && Some(n.range()) != replace
        });
        if dup {
            return Err(format!("{a} ya está dibujado en el programa: cada bloque se usa una sola vez"));
        }
    }
    let tpl = template_for(xml, &doc, kind);
    let ent = make_entity(tpl.as_deref(), kind, (row, col), conn, descriptor, expression);
    let out = match replace {
        Some(r) => splice(xml, r, &ent),
        None => insert_entity(xml, rn, &ent)?,
    };
    match &block_addr {
        Some(a) => ensure_config(&out, kind, a),
        None => Ok(out),
    }
}

fn delete(xml: &str, (pou, rung): (usize, usize), (row, col): (usize, usize)) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    let e = ents(rn)
        .into_iter()
        .find(|e| row >= e.row && row < e.row + e.height() && col >= e.col && col < e.col + e.width())
        .ok_or("no hay ningún elemento en esa celda")?;
    let (oc, conn, erow) = (e.out_col(), e.conn, e.row);
    let mut out = remove_range(xml, e.range);
    if conn.down {
        out = set_vflag(&out, (pou, rung), (erow + 1, oc), true, false)?;
    }
    if conn.up && erow > 0 {
        out = set_vflag(&out, (pou, rung), (erow - 1, oc), false, false)?;
    }
    Ok(out)
}

fn set(
    xml: &str,
    (pou, rung): (usize, usize),
    (row, col): (usize, usize),
    descriptor: Option<&str>,
    expression: Option<&str>,
    left: Option<bool>,
    right: Option<bool>,
) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    let e = ents(rn)
        .into_iter()
        .find(|e| row >= e.row && row < e.row + e.height() && col >= e.col && col < e.col + e.width())
        .ok_or("no hay ningún elemento en esa celda")?;
    let mut t = xml[e.range.clone()].to_string();
    if let Some(d) = descriptor {
        t = set_tag(&t, "Descriptor", Some(d).filter(|d| !d.is_empty()));
        // El símbolo viejo ya no corresponde a la dirección nueva.
        t = set_tag(&t, "Symbol", None);
    }
    if let (Some(x), Some(tag)) = (expression, expr_tag(&e.kind)) {
        t = set_tag(&t, tag, Some(x).filter(|d| !d.is_empty()));
    }
    let mut c = e.conn;
    if let Some(l) = left {
        c.left = l;
    }
    if let Some(r) = right {
        c.right = r;
    }
    if c != e.conn {
        t = set_tag(&t, "ChosenConnection", Some(&conn_text(c)));
    }
    Ok(splice(xml, e.range, &t))
}

/// Pone o saca `Up`/`Down` en el elemento cuya columna de salida es `oc` en la fila `row`.
/// Si no existe y se pide poner el flag, crea un `VerticalLine`; si queda sin conexiones, lo borra.
fn set_vflag(
    xml: &str,
    (pou, rung): (usize, usize),
    (row, oc): (usize, usize),
    up: bool,
    on: bool,
) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    let found = ents(rn).into_iter().find(|e| e.row == row && e.out_col() == oc);
    match found {
        Some(e) => {
            let mut c = e.conn;
            if up {
                c.up = on;
            } else {
                c.down = on;
            }
            if e.kind == "VerticalLine" && c == Connections::default() {
                return Ok(remove_range(xml, e.range));
            }
            let t = set_tag(&xml[e.range.clone()], "ChosenConnection", Some(&conn_text(c)));
            Ok(splice(xml, e.range, &t))
        }
        None if on => {
            if row >= MAX_ROWS {
                return Err("fila fuera de rango".into());
            }
            let c = Connections { up, down: !up, ..Connections::default() };
            let tpl = template_for(xml, &doc, "VerticalLine");
            let ent = make_entity(tpl.as_deref(), "VerticalLine", (row, oc), c, None, None);
            insert_entity(xml, rn, &ent)
        }
        None => Ok(xml.to_string()),
    }
}

fn vlink(xml: &str, (pou, rung): (usize, usize), (row, col): (usize, usize)) -> Result<String, String> {
    if row + 1 >= MAX_ROWS {
        return Err("no hay fila de abajo".into());
    }
    let (oc, a_down, b_row_ok) = {
        let doc = Document::parse(xml).map_err(|e| e.to_string())?;
        let rn = rung_node(&doc, pou, rung)?;
        let es = ents(rn);
        let cover = |r: usize, c: usize| {
            es.iter().find(|e| r >= e.row && r < e.row + e.height() && c >= e.col && c < e.col + e.width())
        };
        let a = cover(row, col);
        let oc = a.map(|e| e.out_col()).unwrap_or(col);
        // Abajo debe haber nada o un elemento cuya salida caiga en la misma columna.
        let ok = match cover(row + 1, oc) {
            None => true,
            Some(b) => b.out_col() == oc && b.row == row + 1,
        };
        (oc, a.map(|e| e.conn.down).unwrap_or(false), ok)
    };
    if !b_row_ok {
        return Err("abajo hay un bloque que no termina en esa columna".into());
    }
    if a_down {
        let out = set_vflag(xml, (pou, rung), (row, oc), false, false)?;
        return set_vflag(&out, (pou, rung), (row + 1, oc), true, false);
    }
    let out = set_vflag(xml, (pou, rung), (row, oc), false, true)?;
    let out = set_vflag(&out, (pou, rung), (row + 1, oc), true, true)?;
    // La rama de abajo se une al nodo de arriba: si su salida a la derecha no llevaba a nada, se quita.
    let doc = Document::parse(&out).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    let es = ents(rn);
    if let Some(b) = es.iter().find(|e| e.row == row + 1 && e.out_col() == oc) {
        let feeds = es.iter().any(|n| n.row == row + 1 && n.col == oc + 1 && n.conn.left);
        let is_line = b.kind != "VerticalLine";
        if b.conn.right && !feeds && is_line && !ElementKind::from_xml(&b.kind).is_block() {
            let mut c = b.conn;
            c.right = false;
            let t = set_tag(&out[b.range.clone()], "ChosenConnection", Some(&conn_text(c)));
            return Ok(splice(&out, b.range.clone(), &t));
        }
    }
    Ok(out)
}

fn add_rung(xml: &str, pou: usize) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let p = pou_node(&doc, pou)?;
    let rs = child(p, "Rungs").ok_or("el POU no tiene la sección Rungs")?;
    let tpl_node = named(rs, "RungEntity").last().or_else(|| {
        doc.descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "RungEntity")
    });
    let new = match tpl_node {
        Some(n) => {
            let mut t = xml[n.range()].to_string();
            t = set_raw(&t, "LadderElements", "");
            t = set_raw(&t, "InstructionLines", "");
            for tag in ["Name", "MainComment", "Label"] {
                t = set_raw(&t, tag, "");
            }
            t
        }
        None => "<RungEntity><LadderElements /><InstructionLines /><Name /><MainComment /></RungEntity>"
            .to_string(),
    };
    let r = rs.range();
    if xml[r.clone()].ends_with("/>") {
        Ok(splice(xml, r, &format!("<Rungs>{new}</Rungs>")))
    } else {
        let close = r.end - "</Rungs>".len();
        Ok(splice(xml, close..close, &new))
    }
}

fn del_rung(xml: &str, pou: usize, rung: usize) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    Ok(remove_range(xml, rn.range()))
}

// --- bloques de función: configuración ------------------------------------

struct FbSpec {
    prefix: &'static str,
    section: &'static str,
    item: &'static str,
    max: usize,
}

fn fb_spec(kind: &str) -> Option<FbSpec> {
    match kind {
        "Timer" => Some(FbSpec { prefix: "%TM", section: "Timers", item: "TimerTM", max: 254 }),
        "Counter" => Some(FbSpec { prefix: "%C", section: "Counters", item: "Counter", max: 254 }),
        "Drum" => Some(FbSpec { prefix: "%DR", section: "Drums", item: "Drum", max: 7 }),
        _ => None,
    }
}

/// Tipo de bloque según el prefijo de la dirección.
fn fb_kind_of(addr: &str) -> Option<&'static str> {
    if addr.starts_with("%TM") {
        Some("Timer")
    } else if addr.starts_with("%DR") {
        Some("Drum")
    } else if addr.starts_with("%C") {
        Some("Counter")
    } else {
        None
    }
}

fn fb_index(spec: &FbSpec, addr: &str) -> Option<usize> {
    let d = addr.strip_prefix(spec.prefix)?;
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    d.parse().ok().filter(|n| *n <= spec.max)
}

fn config_node<'a, 'i>(doc: &'a Document<'i>, spec: &FbSpec, addr: &str) -> Option<Node<'a, 'i>> {
    let sc = child(doc.root_element(), "SoftwareConfiguration")?;
    let sec = child(sc, spec.section)?;
    named(sec, spec.item)
        .find(|n| child(*n, "Address").and_then(|a| a.text()).map(str::trim) == Some(addr))
}

/// Primer número libre (ni dibujado ni configurado) para ese tipo de bloque.
fn next_free(doc: &Document, kind: &str, spec: &FbSpec) -> Result<usize, String> {
    let mut used = std::collections::HashSet::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        let name = n.tag_name().name();
        let addr = if name == "LadderEntity"
            && child(n, "ElementType").and_then(|c| c.text()).map(str::trim) == Some(kind)
        {
            child(n, "Descriptor").and_then(|c| c.text())
        } else if name == spec.item {
            child(n, "Address").and_then(|c| c.text())
        } else {
            None
        };
        if let Some(i) = addr.and_then(|a| fb_index(spec, a.trim())) {
            used.insert(i);
        }
    }
    (0..=spec.max)
        .find(|i| !used.contains(i))
        .ok_or_else(|| format!("no quedan direcciones {}n libres", spec.prefix))
}

/// Reemplaza el texto de `<tag>` (lo agrega antes de `</close>` si falta).
fn set_text(t: &str, tag: &str, v: Option<&str>, close: &str) -> String {
    let rep = match v {
        Some(x) => format!("<{tag}>{}</{tag}>", esc(x)),
        None => format!("<{tag} />"),
    };
    match find_tag(t, tag) {
        Some((s, e)) => splice(t, s..e, &rep),
        None if v.is_some() => match t.rfind(&format!("</{close}>")) {
            Some(p) => splice(t, p..p, &rep),
            None => t.to_string(),
        },
        None => t.to_string(),
    }
}

/// Vacía todas las apariciones de `<tag>...</tag>`.
fn clear_all(t: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut rest = t;
    while let Some(s) = rest.find(&open) {
        match rest[s..].find(&close) {
            Some(e) => {
                out.push_str(&rest[..s]);
                out.push_str(&format!("<{tag} />"));
                rest = &rest[s + e + close.len()..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn minimal_cfg(kind: &str) -> String {
    match kind {
        "Timer" => "<TimerTM><Address /><Index /><Symbol /><Comment /><Type>TON</Type><Preset>1</Preset><Base>OneSecond</Base></TimerTM>",
        "Counter" => "<Counter><Address /><Index /><Symbol /><Comment /><Preset>1</Preset></Counter>",
        _ => "<Drum><Address /><Index /><Symbol /><Comment /><StepsNumber>2</StepsNumber><Bits /></Drum>",
    }
    .to_string()
}

/// Si el bloque no tiene entrada en la configuración, la crea con valores por defecto.
fn ensure_config(xml: &str, kind: &str, addr: &str) -> Result<String, String> {
    let spec = fb_spec(kind).ok_or("tipo de bloque desconocido")?;
    let idx = fb_index(&spec, addr).ok_or("dirección de bloque inválida")?;
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    if config_node(&doc, &spec, addr).is_some() {
        return Ok(xml.to_string());
    }
    let sc = child(doc.root_element(), "SoftwareConfiguration").ok_or("falta SoftwareConfiguration")?;
    let sec = child(sc, spec.section);
    let tpl = sec.and_then(|s| named(s, spec.item).next()).map(|n| xml[n.range()].to_string());
    let mut e = tpl.unwrap_or_else(|| minimal_cfg(kind));
    e = set_text(&e, "Address", Some(addr), spec.item);
    e = set_text(&e, "Index", Some(&idx.to_string()), spec.item);
    e = set_text(&e, "Symbol", None, spec.item);
    e = set_text(&e, "Comment", None, spec.item);
    match kind {
        "Timer" => {
            e = set_text(&e, "Type", Some("TON"), spec.item);
            e = set_text(&e, "Preset", Some("1"), spec.item);
            if find_tag(&e, "Base").is_none() {
                e = set_text(&e, "Base", Some("OneSecond"), spec.item);
            }
        }
        "Counter" => e = set_text(&e, "Preset", Some("1"), spec.item),
        _ => {
            e = clear_all(&e, "Outputs");
            e = e.replace("<Used>true</Used>", "<Used>false</Used>");
            e = set_text(&e, "StepsNumber", Some("2"), spec.item);
        }
    }
    let s = spec.section;
    Ok(match sec {
        Some(sn) => {
            let r = sn.range();
            if xml[r.clone()].ends_with("/>") {
                splice(xml, r, &format!("<{s}>{e}</{s}>"))
            } else {
                let close = r.end - format!("</{s}>").len();
                splice(xml, close..close, &e)
            }
        }
        None => {
            let close = sc.range().end - "</SoftwareConfiguration>".len();
            splice(xml, close..close, &format!("<{s}>{e}</{s}>"))
        }
    })
}

/// Bases de tiempo (los nombres de 10 ms, 1 ms y 1 min están deducidos por analogía).
pub const TIMER_BASES: &[&str] = &[
    "OneMilliSecond",
    "TenMilliSeconds",
    "OneHundredMilliSeconds",
    "OneSecond",
    "OneMinute",
];

fn block_cfg(
    xml: &str,
    address: &str,
    preset: Option<u32>,
    base: Option<&str>,
    ttype: Option<&str>,
) -> Result<String, String> {
    let addr = address.trim().to_uppercase();
    let kind = fb_kind_of(&addr).filter(|k| *k != "Drum").ok_or("la dirección debe ser %TMn o %Cn")?;
    let spec = fb_spec(kind).unwrap();
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let n = config_node(&doc, &spec, &addr).ok_or(format!("{addr} no tiene configuración en el proyecto"))?;
    let r = n.range();
    let mut t = xml[r.clone()].to_string();
    if let Some(p) = preset {
        let max = if kind == "Timer" { 9999 } else { 65535 };
        if p > max {
            return Err(format!("el preset máximo es {max}"));
        }
        t = set_text(&t, "Preset", Some(&p.to_string()), spec.item);
    }
    if kind == "Timer" {
        if let Some(b) = base {
            if !TIMER_BASES.contains(&b) {
                return Err(format!("base de tiempo desconocida: {b}"));
            }
            t = set_text(&t, "Base", Some(b), spec.item);
        }
        if let Some(ty) = ttype {
            if !["TON", "TOF", "TP"].contains(&ty) {
                return Err("el tipo debe ser TON, TOF o TP".into());
            }
            t = set_text(&t, "Type", Some(ty), spec.item);
        }
    }
    Ok(splice(xml, r, &t))
}

fn drum_cfg(
    xml: &str,
    address: &str,
    steps: Option<usize>,
    bit: Option<usize>,
    output: Option<&str>,
    step: Option<usize>,
    on: Option<bool>,
) -> Result<String, String> {
    let addr = address.trim().to_uppercase();
    let spec = fb_spec("Drum").unwrap();
    if fb_index(&spec, &addr).is_none() {
        return Err("la dirección debe ser %DRn".into());
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let n = config_node(&doc, &spec, &addr).ok_or(format!("{addr} no tiene configuración en el proyecto"))?;
    let r = n.range();
    let mut t = xml[r.clone()].to_string();
    if let Some(s) = steps {
        if !(1..=16).contains(&s) {
            return Err("un tambor tiene de 1 a 16 pasos".into());
        }
        t = set_text(&t, "StepsNumber", Some(&s.to_string()), "Drum");
    }
    if let Some(b) = bit {
        if b > 15 {
            return Err("un tambor tiene salidas 0 a 15".into());
        }
        if let Some(o) = output {
            if !o.is_empty() && !(o.starts_with("%Q") || o.starts_with("%M")) {
                return Err("la salida del tambor debe ser un bit %Q o %M".into());
            }
        }
        let toggle = match (step, on) {
            (Some(s), Some(v)) => Some((s, v)),
            _ => None,
        };
        let nsteps = {
            let d = Document::parse(&t).map_err(|e| e.to_string())?;
            child(d.root_element(), "StepsNumber")
                .and_then(|c| c.text())
                .and_then(|x| x.trim().parse::<usize>().ok())
                .unwrap_or(16)
        };
        if let Some((s, _)) = toggle {
            if s >= nsteps {
                return Err(format!("el tambor tiene {nsteps} pasos (0 a {})", nsteps - 1));
            }
        }
        if output.is_some() || toggle.is_some() {
            t = edit_bit(&t, b, output, toggle, nsteps)?;
        }
    }
    Ok(splice(xml, r, &t))
}

fn edit_bit(
    t: &str,
    b: usize,
    output: Option<&str>,
    toggle: Option<(usize, bool)>,
    nsteps: usize,
) -> Result<String, String> {
    let doc = Document::parse(t).map_err(|e| e.to_string())?;
    let bits = child(doc.root_element(), "Bits");
    let found = bits.and_then(|bn| {
        named(bn, "BitForDrum").find(|x| {
            child(*x, "Index").and_then(|i| i.text()).and_then(|s| s.trim().parse::<usize>().ok()) == Some(b)
        })
    });
    let mut bt = match found {
        Some(f) => t[f.range()].to_string(),
        None => format!("<BitForDrum><Index>{b}</Index><Steps /><Outputs /></BitForDrum>"),
    };
    if let Some((si, on)) = toggle {
        let bdoc = Document::parse(&bt).map_err(|e| e.to_string())?;
        let mut v: Vec<String> = child(bdoc.root_element(), "Steps")
            .map(|s| named(s, "Step").map(|x| bt[x.range()].to_string()).collect())
            .unwrap_or_default();
        while v.len() < nsteps.max(si + 1) {
            v.push("<Step />".into());
        }
        let mut st = v[si].clone();
        if st.ends_with("/>") {
            st = "<Step></Step>".into();
        }
        v[si] = set_text(&st, "Used", Some(if on { "true" } else { "false" }), "Step");
        let joined = v.concat();
        drop(bdoc);
        bt = set_raw(&bt, "Steps", &joined);
    }
    if let Some(o) = output {
        bt = set_text(&bt, "Outputs", Some(o).filter(|x| !x.is_empty()), "BitForDrum");
    }
    Ok(match (found, bits) {
        (Some(f), _) => splice(t, f.range(), &bt),
        (None, Some(bn)) => {
            let r = bn.range();
            if t[r.clone()].ends_with("/>") {
                splice(t, r, &format!("<Bits>{bt}</Bits>"))
            } else {
                let close = r.end - "</Bits>".len();
                splice(t, close..close, &bt)
            }
        }
        (None, None) => {
            let p = t.rfind("</Drum>").ok_or("tambor mal formado")?;
            splice(t, p..p, &format!("<Bits>{bt}</Bits>"))
        }
    })
}
