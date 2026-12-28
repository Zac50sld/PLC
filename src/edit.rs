//! Edición del ladder directamente sobre el texto XML del `.smbp`.
//!
//! No se reescribe el archivo entero: cada operación localiza el elemento con los rangos de
//! bytes de `roxmltree` y cambia sólo ese trozo de texto. Así la configuración de hardware,
//! los temporizadores, los contadores y todo lo que este programa no entiende quedan tal cual.
//!
//! Limitaciones conocidas:
//! - Los tambores se pueden crear y configurar desde el editor. Sus salidas se limitan a marcas
//!   `%M` y salidas digitales `%Q`; temporizadores y contadores todavía no se crean desde acá.
//! - Las instrucciones IL guardadas en cada rung **no se regeneran**: pueden quedar
//!   desactualizadas respecto del dibujo hasta que Machine Expert Basic las recalcule.

use std::ops::Range;

use roxmltree::{Document, Node};

use crate::model::{Connections, ElementKind};
use crate::parser::parse_str;

/// Tipos que se pueden crear.
pub const PLACEABLE: &[&str] = &[
    "Timer",
    "Counter",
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
    "Expr",
    "Drum",
];

const COLS: usize = 11;
const MAX_ROWS: usize = 32;

/// Un tramo de cable dibujado arrastrando en el editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireSeg {
    /// Tramo horizontal en la celda `(row, col)` conectando los lados indicados.
    H { row: usize, col: usize, left: bool, right: bool },
    /// Tramo vertical en la columna de salida del elemento que cubre `(row, col)`,
    /// uniendo `row` con `row + 1`.
    V { row: usize, col: usize },
}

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
    /// Dibuja uno o varios tramos de cable horizontales y/o verticales en una sola operación.
    Wire { pou: usize, rung: usize, segs: Vec<WireSeg> },
    AddRung { pou: usize },
    DelRung { pou: usize, rung: usize },
    /// Preset (y, en temporizadores, base y tipo) de `%TMn` o `%Cn`.
    ConfigureBlock { address: String, preset: u32, base: String, kind: String },
    ConfigureDrum { address: String, steps: usize, outputs: Vec<String>, masks: Vec<u8> },
}

/// Normaliza una dirección PLC: quita espacios, antepone `%` si falta y pasa letras a mayúsculas.
pub fn normalize_address(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let up = trimmed.to_ascii_uppercase();
    if up.starts_with('%') {
        up
    } else {
        format!("%{up}")
    }
}

/// Valida y normaliza el operando de un elemento (rechaza entradas `%I` en bobinas).
fn validate_descriptor(kind: &str, raw: &str) -> Result<String, String> {
    let norm = normalize_address(raw);
    if norm.is_empty() {
        return Ok(norm);
    }
    if let Some((prefix, ..)) = block_section(kind) {
        block_index(prefix, &norm)?;
        return Ok(norm);
    }
    if crate::memory::parse_operand(&norm).is_none() {
        return Err(format!(
            "dirección inválida: «{norm}» (por ejemplo %I0.0, %Q0.0 o %M0)"
        ));
    }
    if ElementKind::from_xml(kind).is_coil() && norm.starts_with("%I") {
        return Err(format!(
            "una bobina no puede usar una entrada ({norm}). Usá una salida (%Q), marca (%M) o bit de palabra (%MW0:X0)"
        ));
    }
    Ok(norm)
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
        Op::Wire { pou, rung, segs } => wire(xml, (*pou, *rung), segs)?,
        Op::AddRung { pou } => add_rung(xml, *pou)?,
        Op::DelRung { pou, rung } => del_rung(xml, *pou, *rung)?,
        Op::ConfigureBlock { address, preset, base, kind } => configure_block(xml, address, *preset, base, kind)?,
        Op::ConfigureDrum { address, steps, outputs, masks } => {
            configure_drum(xml, address, *steps, outputs, masks)?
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
    if let Ok(doc) = Document::parse(t) {
        if let Some(n) = child(doc.root_element(), tag) {
            let r = n.range();
            return Some((r.start, r.end));
        }
    }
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
        // Antes del cierre del elemento (LadderEntity, TimerTM o Counter).
        None if v.is_some() => match t.rfind("</") {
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
    if txt.trim_end().ends_with("/>") {
        Ok(splice(xml, r, &format!("<LadderElements>{entity}</LadderElements>")))
    } else {
        let close = txt
            .rfind("</LadderElements>")
            .map(|i| r.start + i)
            .ok_or("no se encontró el cierre </LadderElements>")?;
        Ok(splice(xml, close..close, entity))
    }
}

fn valid_drum_address(address: &str) -> bool {
    address.strip_prefix("%DR").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

fn append_xml_child(xml: &str, range: Range<usize>, tag: &str, child_xml: &str) -> String {
    let parent = &xml[range.clone()];
    if parent.trim_end().ends_with("/>") {
        let name = parent[1..].split(|c: char| c.is_whitespace() || c == '/' || c == '>').next().unwrap_or(tag);
        splice(xml, range, &format!("<{name}>{child_xml}</{name}>"))
    } else {
        let close = format!("</{tag}>");
        let p = parent.rfind(&close).map(|i| range.start + i).unwrap_or(range.end);
        splice(xml, p..p, child_xml)
    }
}

fn ensure_drum(xml: &str, address: &str) -> Result<String, String> {
    let address = address.trim().to_ascii_uppercase();
    if !valid_drum_address(&address) {
        return Err("la dirección del tambor debe tener el formato %DR0".into());
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let sc = child(doc.root_element(), "SoftwareConfiguration").ok_or("falta SoftwareConfiguration")?;
    if doc.descendants().any(|n| {
        n.is_element() && n.tag_name().name() == "Drum"
            && child(n, "Address").and_then(|a| a.text()).map(str::trim) == Some(address.as_str())
    }) {
        return Ok(xml.to_string());
    }
    let index = address[3..].parse::<usize>().map_err(|_| "índice de tambor inválido")?;
    let empty_drum = format!(
        "<Drum><Address>{address}</Address><Index>{index}</Index><Symbol /><Comment /><Bits /><StepsNumber>8</StepsNumber></Drum>"
    );
    if let Some(drums) = child(sc, "Drums") {
        let r = drums.range();
        let content = (0..16).map(|bit| drum_bit_xml(bit, 8, None, 0)).collect::<String>();
        let drum = empty_drum.replace("<Bits />", &format!("<Bits>{content}</Bits>"));
        Ok(append_xml_child(xml, r, "Drums", &drum))
    } else {
        let content = (0..16).map(|bit| drum_bit_xml(bit, 8, None, 0)).collect::<String>();
        let drum = empty_drum.replace("<Bits />", &format!("<Bits>{content}</Bits>"));
        let section = format!("<Drums>{drum}</Drums>");
        let r = sc.range();
        let parent = &xml[r.clone()];
        if parent.trim_end().ends_with("/>") {
            let p = parent.find("/> ").or_else(|| parent.find("/>")).unwrap_or(parent.len() - 2);
            Ok(splice(xml, r.start + p..r.end, &format!(">{section}</SoftwareConfiguration>")))
        } else {
            let p = parent.rfind("</SoftwareConfiguration>").map(|i| r.start + i).ok_or("SoftwareConfiguration no se pudo editar")?;
            Ok(splice(xml, p..p, &section))
        }
    }
}

/// (prefijo de dirección, sección del XML, etiqueta de cada entrada) de un bloque.
fn block_section(kind: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match kind {
        "Timer" => Some(("%TM", "Timers", "TimerTM")),
        "Counter" => Some(("%C", "Counters", "Counter")),
        _ => None,
    }
}

fn block_index(prefix: &str, address: &str) -> Result<u32, String> {
    address
        .strip_prefix(prefix)
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| *n <= 254)
        .ok_or_else(|| format!("dirección inválida: «{address}» (usá {prefix}0 a {prefix}254)"))
}

fn block_of(address: &str) -> (&'static str, &'static str, &'static str) {
    let kind = if address.starts_with("%TM") { "Timer" } else { "Counter" };
    block_section(kind).expect("tipo de bloque conocido")
}

fn find_block<'a, 'i>(doc: &'a Document<'i>, tag: &str, address: &str) -> Option<Node<'a, 'i>> {
    doc.descendants().find(|n| {
        n.is_element() && n.tag_name().name() == tag
            && child(*n, "Address").and_then(|a| a.text()).map(str::trim) == Some(address)
    })
}

/// Declara el temporizador o contador en el proyecto si todavía no existe.
fn ensure_block(xml: &str, address: &str) -> Result<String, String> {
    let (prefix, section, tag) = block_of(address);
    let index = block_index(prefix, address)?;
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    if find_block(&doc, tag, address).is_some() {
        return Ok(xml.to_string());
    }
    let values = if prefix == "%TM" { "<Preset>5</Preset><Base>OneSecond</Base>" } else { "<Preset>10</Preset>" };
    let entry = format!("<{tag}><Address>{address}</Address><Index>{index}</Index><Symbol /><Comment />{values}</{tag}>");
    let sc = child(doc.root_element(), "SoftwareConfiguration").ok_or("falta SoftwareConfiguration")?;
    if let Some(list) = child(sc, section) {
        return Ok(append_xml_child(xml, list.range(), section, &entry));
    }
    let range = sc.range();
    let close = xml[range.clone()]
        .rfind("</SoftwareConfiguration>")
        .map(|i| range.start + i)
        .ok_or("SoftwareConfiguration no se pudo editar")?;
    Ok(splice(xml, close..close, &format!("<{section}>{entry}</{section}>")))
}

fn configure_block(xml: &str, address: &str, preset: u32, base: &str, kind: &str) -> Result<String, String> {
    const BASES: [&str; 5] = ["OneMilliSecond", "TenMilliSeconds", "OneHundredMilliSeconds", "OneSecond", "OneMinute"];
    let address = normalize_address(address);
    let (prefix, _, tag) = block_of(&address);
    block_index(prefix, &address)?;
    if preset > 9999 {
        return Err("el preset va de 0 a 9999".into());
    }
    let timer = prefix == "%TM";
    if timer && (!BASES.contains(&base) || !["TON", "TOF", "TP"].contains(&kind)) {
        return Err("base de tiempo o tipo de temporizador inválido".into());
    }
    let xml = ensure_block(xml, &address)?;
    let doc = Document::parse(&xml).map_err(|e| e.to_string())?;
    let range = find_block(&doc, tag, &address).ok_or("no se encontró el bloque")?.range();
    let mut t = set_tag(&xml[range.clone()], "Preset", Some(&preset.to_string()));
    if timer {
        t = set_tag(&t, "Base", Some(base));
        // TON es el valor por defecto: el XML de Schneider no lo escribe.
        t = set_tag(&t, "Type", (kind != "TON").then_some(kind));
    }
    Ok(splice(&xml, range, &t))
}

fn drum_bit_xml(index: usize, steps: usize, output: Option<&str>, mask: u8) -> String {
    let cells = (0..8).map(|step| {
        if step >= steps {
            "<Step><Available>false</Available></Step>".to_string()
        } else if mask & (1 << step) != 0 {
            "<Step><Used>true</Used></Step>".to_string()
        } else {
            "<Step />".to_string()
        }
    }).collect::<String>();
    let out = output.filter(|s| !s.trim().is_empty()).map(|s| format!("<Outputs>{}</Outputs>", esc(s.trim()))).unwrap_or_default();
    format!("<BitForDrum><Index>{index}</Index><Steps>{cells}</Steps>{out}</BitForDrum>")
}

fn configure_drum(xml: &str, address: &str, steps: usize, outputs: &[String], masks: &[u8]) -> Result<String, String> {
    let address = address.trim().to_ascii_uppercase();
    if !valid_drum_address(&address) { return Err("la dirección del tambor debe tener el formato %DR0".into()); }
    if !(1..=8).contains(&steps) { return Err("el tambor debe tener entre 1 y 8 pasos".into()); }
    if outputs.len() != 16 || masks.len() != 16 { return Err("la configuración debe incluir los 16 bits del tambor".into()); }
    let active_mask = ((1u16 << steps) - 1) as u8;
    let mut unique = std::collections::HashSet::new();
    for (i, output) in outputs.iter().enumerate() {
        let output = output.trim().to_ascii_uppercase();
        if masks[i] & active_mask != 0 && output.is_empty() {
            return Err(format!("asigná una marca al Bit {i} antes de marcar sus pasos"));
        }
        if !output.is_empty() {
            let valid = matches!(crate::memory::parse_operand(&output), Some(crate::memory::Operand::Bit(ref a)) if a.starts_with("%M") || a.starts_with("%Q"));
            if !valid { return Err(format!("dirección inválida para el Bit {i}: usá, por ejemplo, %M1 o %Q0.0")); }
            if !unique.insert(output.clone()) { return Err(format!("la marca {output} está asignada a más de un bit")); }
        }
    }
    let mut out = ensure_drum(xml, &address)?;
    let doc = Document::parse(&out).map_err(|e| e.to_string())?;
    let drum = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "Drum"
        && child(*n, "Address").and_then(|a| a.text()).map(str::trim) == Some(address.as_str()))
        .ok_or("no se pudo crear la configuración del tambor")?;
    let r = drum.range();
    let mut text = out[r.clone()].to_string();
    let index = address[3..].parse::<usize>().unwrap_or(0).to_string();
    text = replace_child(&text, "Address", &address);
    text = replace_child(&text, "Index", &index);
    text = replace_child(&text, "StepsNumber", &steps.to_string());
    let bits = (0..16).map(|i| drum_bit_xml(i, steps, Some(&outputs[i]), masks[i] & active_mask)).collect::<String>();
    text = set_raw(&text, "Bits", &bits);
    out = splice(&out, r, &text);
    Document::parse(&out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn replace_child(xml: &str, tag: &str, value: &str) -> String {
    let rep = format!("<{tag}>{}</{tag}>", esc(value));
    match find_tag(xml, tag) {
        Some((s,e)) => splice(xml, s..e, &rep),
        None => xml.rfind("</Drum>").map(|p| splice(xml, p..p, &rep)).unwrap_or_else(|| xml.to_string()),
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
    // El bloque de comparación/operación es uno solo: al final del rung (cols 9–10) opera; antes, compara.
    let actual_kind = if kind == "Expr" {
        if col >= COLS - 2 {
            "Operation"
        } else {
            "Comparison"
        }
    } else {
        kind
    };
    let k = ElementKind::from_xml(actual_kind);
    let (w, h) = (k.width(), k.height());
    // Si un bloque de 2 columnas se coloca en la última columna, se corre automáticamente 1 a la izquierda.
    let col = if col < COLS && col + w > COLS {
        COLS - w
    } else {
        col
    };
    let expr_norm = if expr_tag(actual_kind).is_some() {
        let expr = expression.map(str::trim).unwrap_or("");
        if !expr.is_empty() {
            if actual_kind == "Comparison" {
                crate::expr::parse_expr(expr).map_err(|m| format!("expresión inválida: {m}"))?;
            } else if actual_kind == "Operation" {
                crate::expr::parse_stmt(expr).map_err(|m| format!("operación inválida: {m}"))?;
            }
        }
        (!expr.is_empty()).then(|| expr.to_string())
    } else {
        None
    };
    let desc_norm = if expr_tag(actual_kind).is_none() && actual_kind != "Line" && actual_kind != "VerticalLine" {
        let d = validate_descriptor(actual_kind, descriptor.unwrap_or(""))?;
        if actual_kind == "Drum" && !d.is_empty() && !valid_drum_address(&d) {
            return Err("la dirección del tambor debe tener el formato %DR0".into());
        }
        (!d.is_empty()).then_some(d)
    } else {
        None
    };
    if let (Some(_), Some(addr)) = (block_section(actual_kind), desc_norm.as_deref()) {
        let xml = ensure_block(xml, addr)?;
        return place_entity(&xml, (pou, rung), (row, col), actual_kind, Some(addr), None, w, h);
    }
    if actual_kind == "Drum" {
        if let Some(addr) = desc_norm.as_deref() {
            let xml = ensure_drum(xml, addr)?;
            return place_entity(
                &xml,
                (pou, rung),
                (row, col),
                actual_kind,
                desc_norm.as_deref(),
                expr_norm.as_deref(),
                w,
                h,
            );
        }
    }
    place_entity(
        xml,
        (pou, rung),
        (row, col),
        actual_kind,
        desc_norm.as_deref(),
        expr_norm.as_deref(),
        w,
        h,
    )
}

fn place_entity(xml: &str, (pou, rung): (usize, usize), (row, col): (usize, usize), kind: &str,
    descriptor: Option<&str>, expression: Option<&str>, w: usize, h: usize) -> Result<String, String> {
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
    let norm_desc = match descriptor {
        Some(d) => {
            let nd = validate_descriptor(&e.kind, d)?;
            if e.kind == "Drum" && !nd.is_empty() && !valid_drum_address(&nd) {
                return Err("la dirección del tambor debe tener el formato %DR0".into());
            }
            Some(nd)
        }
        None => None,
    };
    if let (Some(x), Some(_)) = (expression, expr_tag(&e.kind)) {
        let trimmed = x.trim();
        if !trimmed.is_empty() {
            if e.kind == "Comparison" {
                crate::expr::parse_expr(trimmed).map_err(|m| format!("expresión inválida: {m}"))?;
            } else if e.kind == "Operation" {
                crate::expr::parse_stmt(trimmed).map_err(|m| format!("operación inválida: {m}"))?;
            }
        }
    }
    let mut t = xml[e.range.clone()].to_string();
    if let Some(d) = norm_desc.as_deref() {
        t = set_tag(&t, "Descriptor", (!d.is_empty()).then_some(d));
        // El símbolo viejo ya no corresponde a la dirección nueva.
        t = set_tag(&t, "Symbol", None);
    }
    if let (Some(x), Some(tag)) = (expression, expr_tag(&e.kind)) {
        let trimmed = x.trim();
        t = set_tag(&t, tag, (!trimmed.is_empty()).then_some(trimmed));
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
    let out = splice(xml, e.range, &t);
    if block_section(&e.kind).is_some() {
        if let Some(addr) = norm_desc.as_deref().filter(|a| !a.is_empty()) {
            return ensure_block(&out, addr);
        }
    }
    if e.kind == "Drum" {
        if let Some(addr) = norm_desc.as_deref().filter(|a| !a.is_empty()) {
            return ensure_drum(&out, addr);
        }
    }
    Ok(out)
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

fn ensure_vlink(xml: &str, (pou, rung): (usize, usize), (row, col): (usize, usize), toggle_if_present: bool) -> Result<String, String> {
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
        if !toggle_if_present {
            return Ok(xml.to_string());
        }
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
        let is_non_block = b.kind != "VerticalLine" && !ElementKind::from_xml(&b.kind).is_block();
        if b.conn.right && !feeds && is_non_block {
            let mut c = b.conn;
            c.right = false;
            let t = set_tag(&out[b.range.clone()], "ChosenConnection", Some(&conn_text(c)));
            return Ok(splice(&out, b.range.clone(), &t));
        }
    }
    Ok(out)
}

fn wire_h(xml: &str, (pou, rung): (usize, usize), row: usize, col: usize, want_left: bool, want_right: bool) -> Result<String, String> {
    if col >= COLS {
        return Err(format!("columna fuera de rango ({col})"));
    }
    if row >= MAX_ROWS {
        return Err("fila fuera de rango".into());
    }
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    let es = ents(rn);
    let existing = es.into_iter().find(|e| row >= e.row && row < e.row + e.height() && col >= e.col && col < e.col + e.width());
    match existing {
        None => {
            let c = Connections { left: true, right: true, up: false, down: false };
            let tpl = template_for(xml, &doc, "Line");
            let ent = make_entity(tpl.as_deref(), "Line", (row, col), c, None, None);
            insert_entity(xml, rn, &ent)
        }
        Some(e) if e.kind == "VerticalLine" => {
            let c = Connections { left: true, right: true, up: e.conn.up, down: e.conn.down };
            let tpl = template_for(xml, &doc, "Line");
            let ent = make_entity(tpl.as_deref(), "Line", (row, col), c, None, None);
            Ok(splice(xml, e.range, &ent))
        }
        Some(e) => {
            let mut c = e.conn;
            let k = ElementKind::from_xml(&e.kind);
            if want_left {
                c.left = true;
            }
            if want_right && !k.is_coil() && e.kind != "Operation" {
                c.right = true;
            }
            if c == e.conn {
                return Ok(xml.to_string());
            }
            let t = set_tag(&xml[e.range.clone()], "ChosenConnection", Some(&conn_text(c)));
            Ok(splice(xml, e.range, &t))
        }
    }
}

fn wire(xml: &str, target: (usize, usize), segs: &[WireSeg]) -> Result<String, String> {
    if segs.is_empty() {
        return Err("no se dibujó ningún tramo".into());
    }
    let single_v = segs.len() == 1 && matches!(segs[0], WireSeg::V { .. });
    let mut out = xml.to_string();
    for seg in segs {
        out = match *seg {
            WireSeg::H { row, col, left, right } => wire_h(&out, target, row, col, left, right)?,
            WireSeg::V { row, col } => ensure_vlink(&out, target, (row, col), single_v)?,
        };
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
    let txt = &xml[r.clone()];
    if txt.trim_end().ends_with("/>") {
        Ok(splice(xml, r, &format!("<Rungs>{new}</Rungs>")))
    } else {
        let close = txt
            .rfind("</Rungs>")
            .map(|i| r.start + i)
            .ok_or("no se encontró el cierre </Rungs>")?;
        Ok(splice(xml, close..close, &new))
    }
}

fn del_rung(xml: &str, pou: usize, rung: usize) -> Result<String, String> {
    let doc = Document::parse(xml).map_err(|e| e.to_string())?;
    let rn = rung_node(&doc, pou, rung)?;
    Ok(remove_range(xml, rn.range()))
}
