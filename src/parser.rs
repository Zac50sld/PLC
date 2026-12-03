//! Lectura de archivos `.smbp` (XML `ProjectDescriptor`).

use std::fmt;
use std::path::Path;

use roxmltree::{Document, Node};

use crate::model::*;

#[derive(Debug)]
pub enum ParseError {
    Io(String),
    Encoding(String),
    Xml(String),
    Structure(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Io(m) => write!(f, "no se pudo leer el archivo: {m}"),
            ParseError::Encoding(m) => write!(f, "codificación no soportada: {m}"),
            ParseError::Xml(m) => write!(f, "XML inválido: {m}"),
            ParseError::Structure(m) => write!(f, "estructura inesperada: {m}"),
        }
    }
}

impl std::error::Error for ParseError {}

pub fn parse_file<P: AsRef<Path>>(path: P) -> Result<Project, ParseError> {
    let path = path.as_ref();
    let bytes =
        std::fs::read(path).map_err(|e| ParseError::Io(format!("{}: {e}", path.display())))?;
    parse_bytes(&bytes)
}

pub fn parse_bytes(bytes: &[u8]) -> Result<Project, ParseError> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Err(ParseError::Encoding(
            "el archivo es un ZIP, no un XML; exportá el proyecto como XML".into(),
        ));
    }
    let text = decode(bytes)?;
    parse_str(&text)
}

fn decode(bytes: &[u8]) -> Result<String, ParseError> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(rest.to_vec()).map_err(|e| ParseError::Encoding(e.to_string()));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let little = bytes[0] == 0xFF;
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| {
                if little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16(&units).map_err(|e| ParseError::Encoding(e.to_string()));
    }
    String::from_utf8(bytes.to_vec()).map_err(|e| ParseError::Encoding(e.to_string()))
}

pub fn parse_str(xml: &str) -> Result<Project, ParseError> {
    let doc = Document::parse(xml).map_err(|e| ParseError::Xml(e.to_string()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "ProjectDescriptor" {
        return Err(ParseError::Structure(format!(
            "la raíz es <{}>, se esperaba <ProjectDescriptor>",
            root.tag_name().name()
        )));
    }
    let sc = child(root, "SoftwareConfiguration")
        .ok_or_else(|| ParseError::Structure("falta <SoftwareConfiguration>".into()))?;

    let mut project = Project {
        name: text(root, "Name").unwrap_or_default(),
        full_name: text(root, "FullName"),
        version: text(root, "ProjectVersion"),
        ..Project::default()
    };

    if let Some(pous) = child(sc, "Pous") {
        let mut n = 0usize;
        for p in elements_named(pous, "ProgramOrganizationUnits") {
            project.pous.push(parse_pou(p, n)?);
            n += 1;
        }
    }

    if let Some(timers) = child(sc, "Timers") {
        for t in elements_named(timers, "TimerTM") {
            project.timers.push(parse_timer(t));
        }
    }
    if let Some(counters) = child(sc, "Counters") {
        for c in elements_named(counters, "Counter") {
            project.counters.push(parse_counter(c));
        }
    }
    if let Some(drums) = child(sc, "Drums") {
        for d in elements_named(drums, "Drum") {
            project.drums.push(parse_drum(d));
        }
    }
    Ok(project)
}

fn parse_pou(node: Node, ordinal: usize) -> Result<Pou, ParseError> {
    let name = text(node, "Name").unwrap_or_else(|| format!("POU {ordinal}"));
    let section = text(node, "SectionNumber")
        .and_then(|s| s.parse().ok())
        .unwrap_or(ordinal as i32);
    let mut rungs = Vec::new();
    if let Some(r) = child(node, "Rungs") {
        for (i, rung) in elements_named(r, "RungEntity").enumerate() {
            rungs.push(parse_rung(rung, i, &name)?);
        }
    }
    Ok(Pou { name, section, rungs })
}

fn parse_rung(node: Node, index: usize, pou: &str) -> Result<Rung, ParseError> {
    let ctx = format!("POU '{pou}', rung {index}");
    let mut elements = Vec::new();
    if let Some(le) = child(node, "LadderElements") {
        for e in elements_named(le, "LadderEntity") {
            elements.push(parse_element(e, &ctx)?);
        }
    }
    let mut il = Vec::new();
    if let Some(lines) = child(node, "InstructionLines") {
        for l in elements_named(lines, "InstructionLineEntity") {
            il.push(IlLine {
                text: text(l, "InstructionLine").unwrap_or_default(),
                comment: text(l, "Comment"),
            });
        }
    }
    Ok(Rung {
        index,
        name: text(node, "Name").unwrap_or_default(),
        comment: text(node, "MainComment"),
        label: text(node, "Label"),
        elements,
        il,
    })
}

fn parse_element(node: Node, ctx: &str) -> Result<Element, ParseError> {
    let kind_name = text(node, "ElementType")
        .ok_or_else(|| ParseError::Structure(format!("{ctx}: elemento sin <ElementType>")))?;
    let num = |tag: &str| -> Result<usize, ParseError> {
        text(node, tag)
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or_else(|| {
                ParseError::Structure(format!("{ctx}: {kind_name} sin <{tag}> numérico"))
            })
    };
    Ok(Element {
        kind: ElementKind::from_xml(&kind_name),
        row: num("Row")?,
        col: num("Column")?,
        conn: text(node, "ChosenConnection")
            .map(|s| Connections::parse(&s))
            .unwrap_or_default(),
        descriptor: text(node, "Descriptor"),
        symbol: text(node, "Symbol"),
        comment: text(node, "Comment"),
        expression: text(node, "ComparisonExpression")
            .or_else(|| text(node, "OperationExpression")),
    })
}

fn parse_timer(node: Node) -> TimerCfg {
    TimerCfg {
        address: text(node, "Address").unwrap_or_default(),
        symbol: text(node, "Symbol"),
        comment: text(node, "Comment"),
        kind: text(node, "Type").unwrap_or_else(|| "TON".to_string()),
        preset: text(node, "Preset").and_then(|s| s.parse().ok()),
        base: text(node, "Base"),
    }
}

fn parse_counter(node: Node) -> CounterCfg {
    CounterCfg {
        address: text(node, "Address").unwrap_or_default(),
        symbol: text(node, "Symbol"),
        comment: text(node, "Comment"),
        preset: text(node, "Preset").and_then(|s| s.parse().ok()),
    }
}

fn parse_drum(node: Node) -> DrumCfg {
    let mut bits = Vec::new();
    if let Some(b) = child(node, "Bits") {
        for bit in elements_named(b, "BitForDrum") {
            let steps: Vec<StepState> = child(bit, "Steps")
                .map(|st| {
                    elements_named(st, "Step")
                        .map(|s| {
                            if text(s, "Available").as_deref() == Some("false") {
                                StepState::Unavailable
                            } else if text(s, "Used").as_deref() == Some("true") {
                                StepState::On
                            } else {
                                StepState::Off
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            let output = text(bit, "Outputs");
            // El XML trae los 16 bits aunque casi todos estén sin usar.
            if output.is_some() || steps.contains(&StepState::On) {
                bits.push(DrumBit {
                    index: text(bit, "Index").and_then(|s| s.parse().ok()).unwrap_or(0),
                    output,
                    steps,
                });
            }
        }
    }
    DrumCfg {
        address: text(node, "Address").unwrap_or_default(),
        symbol: text(node, "Symbol"),
        comment: text(node, "Comment"),
        steps_number: text(node, "StepsNumber").and_then(|s| s.parse().ok()),
        bits,
    }
}

// --- utilidades sobre roxmltree -------------------------------------------

fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn elements_named<'a, 'b>(
    n: Node<'a, 'b>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'b>> {
    n.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// Texto recortado de un hijo; `None` si no existe o está vacío (`<Symbol />`).
fn text(n: Node, name: &str) -> Option<String> {
    child(n, name)
        .and_then(|c| c.text())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}
