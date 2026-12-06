//! Edición del ladder directamente sobre el texto XML del `.smbp`.
//!
//! No se reescribe el archivo entero: cada operación localiza el elemento con los rangos de
//! bytes de `roxmltree` y cambia sólo ese trozo de texto. Así la configuración de hardware,
//! los temporizadores, los contadores y todo lo que este programa no entiende quedan tal cual.
//!
//! Limitaciones conocidas:
//! - Sólo se pueden **crear** elementos simples (contactos, bobinas, comparaciones,
//!   operaciones y cables). Temporizadores, contadores y tambores necesitan una entrada en la
//!   configuración del proyecto y todavía no se crean desde acá (sí se pueden mover/borrar los
//!   que ya existen).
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
    for e in ents(rn) {
        let overlap = e.row < row + h && row < e.row + e.height() && e.col < col + w && col < e.col + e.width();
        if !overlap {
            continue;
        }
        if e.row == row && e.col == col {
            keep = Connections { up: e.conn.up, down: e.conn.down, ..Connections::default() };
            replace = Some(e.range.clone());
        } else {
            return Err(format!("la celda ({row}, {col}) está ocupada por otro elemento"));
        }
    }
    let mut conn = default_conn(kind);
    conn.up = keep.up;
    conn.down = keep.down;
    let tpl = template_for(xml, &doc, kind);
    let ent = make_entity(tpl.as_deref(), kind, (row, col), conn, descriptor, expression);
    match replace {
        Some(r) => Ok(splice(xml, r, &ent)),
        None => insert_entity(xml, rn, &ent),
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
