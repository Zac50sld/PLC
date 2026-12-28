//! Simulación en el navegador: un servidor HTTP local (sólo `std`) que ejecuta el
//! [`Simulator`] en tiempo real y sirve la página del ladder con una tabla de
//! entradas, las salidas y los enlaces salida -> entrada.
//!
//! Endpoints: `GET /` (página), `GET /api/info` (E/S y símbolos, estático),
//! `GET /api/state` (estado vivo), `POST /api/set?a=%I0.0&v=1`,
//! `POST /api/analog?a=%IW0.100&v=5000`,
//! `POST /api/link?out=%Q0.1&in=%I0.3`, `POST /api/unlink?...` y
//! `POST /api/ctl?cmd=pause|play|reset|speed&v=N`.
//!
//! Con la edición habilitada: `POST /api/edit?op=place|delete|set|vlink|addrung|delrung|undo&...`
//! y `POST /api/save?mode=copy|overwrite`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::edit;
use crate::expr::Env;
use crate::html::render_project_html;
use crate::model::*;
use crate::sim::Simulator;

const MAX_CONFIG: usize = 512 * 1024;
const CSS: &str = include_str!("web/live.css");
const JS: &str = include_str!("web/live.js");
const THEME: &str = include_str!("web/theme.css");
const CUSTOM: &str = include_str!("web/custom.js");

/// Una entrada o salida digital del controlador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IoPoint {
    pub address: String,
    pub symbol: Option<String>,
    pub comment: Option<String>,
}

/// Lee las entradas y salidas digitales configuradas en el XML (incluye módulos de expansión).
pub fn read_io(xml: &str) -> (Vec<IoPoint>, Vec<IoPoint>) {
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return (vec![], vec![]);
    };
    let pick = |tag: &str| -> Vec<IoPoint> {
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == tag)
            .filter_map(|n| {
                let t = |name: &str| {
                    n.children()
                        .find(|c| c.is_element() && c.tag_name().name() == name)
                        .and_then(|c| c.text())
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                };
                Some(IoPoint {
                    address: t("Address")?,
                    symbol: t("Symbol"),
                    comment: t("Comment"),
                })
            })
            .collect()
    };
    (pick("DiscretInput"), pick("DiscretOutput"))
}

/// Si el XML no trae la configuración de E/S, se usan las que aparecen en los rungs.
fn used_io(project: &Project) -> (Vec<IoPoint>, Vec<IoPoint>) {
    let mut ins: BTreeMap<(u32, u32), IoPoint> = BTreeMap::new();
    let mut outs: BTreeMap<(u32, u32), IoPoint> = BTreeMap::new();
    for p in &project.pous {
        for r in &p.rungs {
            for e in &r.elements {
                let Some(d) = &e.descriptor else { continue };
                for (prefix, map) in [("%I", &mut ins), ("%Q", &mut outs)] {
                    if let Some(rest) = d.strip_prefix(prefix) {
                        if let Some((a, b)) = rest.split_once('.') {
                            if let (Ok(a), Ok(b)) = (a.parse(), b.parse()) {
                                map.entry((a, b)).or_insert(IoPoint {
                                    address: d.clone(),
                                    symbol: e.symbol.clone(),
                                    comment: e.comment.clone(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    (ins.into_values().collect(), outs.into_values().collect())
}

pub struct Response {
    pub status: u16,
    pub ctype: &'static str,
    pub body: String,
}

impl Response {
    fn json(body: String) -> Self {
        Response { status: 200, ctype: "application/json; charset=utf-8", body }
    }
    fn ok() -> Self {
        Self::json("{\"ok\":true}".into())
    }
    fn err(status: u16, msg: &str) -> Self {
        Response { status, ctype: "application/json; charset=utf-8", body: format!("{{\"error\":{}}}", js(msg)) }
    }
}

/// Busca en `text` direcciones de palabra con el prefijo dado (`%IW`, `%QW`) y la forma
/// `%IW0.100`. Devuelve las que encuentra, sin repetir y en orden de aparición.
pub fn scan_words(text: &str, prefix: &str, out: &mut Vec<String>) {
    let up = text.to_ascii_uppercase();
    let mut from = 0;
    while let Some(pos) = up[from..].find(prefix) {
        let start = from + pos;
        let rest = &up[start + prefix.len()..];
        let a: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let after = &rest[a.len()..];
        if !a.is_empty() && after.starts_with('.') {
            let b: String = after[1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !b.is_empty() {
                let addr = format!("{prefix}{a}.{b}");
                if !out.contains(&addr) {
                    out.push(addr);
                }
            }
        }
        from = start + prefix.len();
    }
}

/// Rango (mínimo, máximo) de cada entrada/salida analógica según la configuración del XML.
/// Busca el elemento que contiene la dirección (`%IW...`/`%QW...`) y, dentro de él, los
/// elementos cuyo nombre contiene `min` y `max` con un número.
pub fn read_analog_ranges(xml: &str) -> BTreeMap<String, (i64, i64)> {
    let mut out = BTreeMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return out;
    };
    let num = |n: roxmltree::Node| -> Option<i64> {
        n.text()?.trim().replace(',', ".").parse::<f64>().ok().map(|v| v.round() as i64)
    };
    for n in doc.descendants().filter(|n| n.is_element()) {
        let Some(addr) = n.text().map(|t| t.trim().to_ascii_uppercase()) else { continue };
        if !(addr.starts_with("%IW") || addr.starts_with("%QW")) || addr.contains(' ') {
            continue;
        }
        let Some(entry) = n.parent() else { continue };
        let find = |key: &str| {
            entry
                .descendants()
                .filter(|d| {
                    if !d.is_element() {
                        return false;
                    }
                    let name = d.tag_name().name().to_ascii_lowercase();
                    !name.contains("minute")
                        && !name.contains("terminal")
                        && !name.contains("admin")
                        && (name == key || name.starts_with(key) || name.ends_with(key))
                })
                .find_map(num)
        };
        if let (Some(lo), Some(hi)) = (find("min"), find("max")) {
            if lo <= hi {
                out.entry(addr).or_insert((lo, hi));
            }
        }
    }
    out
}

/// Escala física (voltios) de los canales analógicos cuyo tipo está declarado en el XML.
pub fn read_analog_voltage_ranges(xml: &str) -> BTreeMap<String, (f64, f64)> {
    let mut out = BTreeMap::new();
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return out;
    };
    for n in doc.descendants().filter(|n| n.is_element()) {
        let Some(addr) = n.text().map(|t| t.trim().to_ascii_uppercase()) else { continue };
        if !(addr.starts_with("%IW") || addr.starts_with("%QW")) || addr.contains(' ') {
            continue;
        }
        let Some(entry) = n.parent() else { continue };
        let voltage = entry.descendants().filter(|d| d.is_element()).find_map(|d| {
            let kind = d.tag_name().name().to_ascii_lowercase();
            if kind.contains("type_0_10v") {
                Some((0.0, 10.0))
            } else if kind.contains("type_0_5v") {
                Some((0.0, 5.0))
            } else {
                None
            }
        });
        if let Some(v) = voltage {
            out.entry(addr).or_insert(v);
        }
    }
    out
}

/// Entradas y salidas analógicas que usa el programa (el XML y los rungs).
fn analog_io(project: &Project, xml: Option<&str>, prefix: &str) -> Vec<String> {
    let mut found = Vec::new();
    for p in &project.pous {
        for r in &p.rungs {
            for e in &r.elements {
                for t in [&e.descriptor, &e.expression].into_iter().flatten() {
                    scan_words(t, prefix, &mut found);
                }
            }
        }
    }
    if let Some(x) = xml {
        scan_words(x, prefix, &mut found);
    }
    found.sort_by_key(|a| {
        let n: Vec<u32> = a[prefix.len()..].split('.').filter_map(|v| v.parse().ok()).collect();
        (n.first().copied().unwrap_or(0), n.get(1).copied().unwrap_or(0))
    });
    found
}

/// Estado de la edición: el XML actual (fuente de verdad), el historial para deshacer y dónde guardar.
struct EditState {
    xml: String,
    path: PathBuf,
    bom: bool,
    dirty: bool,
    history: Vec<String>,
    redo: Vec<String>,
    rev: u32,
}

/// Estado completo de la simulación en vivo.
pub struct Live {
    project: Project,
    sim: Simulator,
    manual: BTreeMap<String, bool>,
    links: Vec<(String, String)>,
    analog_links: Vec<(String, String)>,
    paused: bool,
    speed: u32,
    acc_ms: f64,
    inputs: Vec<IoPoint>,
    outputs: Vec<IoPoint>,
    /// Entradas analógicas (`%IW...`) con su valor manual, y salidas analógicas (`%QW...`).
    ain: Vec<String>,
    aout: Vec<String>,
    analog: BTreeMap<String, i64>,
    /// Rango (mín., máx.) configurado de cada analógica; por defecto 0 a 10000.
    ranges: BTreeMap<String, (i64, i64)>,
    volts: BTreeMap<String, (f64, f64)>,
    symbols: BTreeMap<String, String>,
    source: String,
    edit: Option<EditState>,
    page: String,
}

impl Live {
    /// `xml` es el texto del `.smbp` (para leer la configuración de E/S); si es `None`, se
    /// deducen las E/S de los rungs.
    pub fn new(project: Project, source: &str, xml: Option<&str>) -> Self {
        let (mut inputs, mut outputs) = xml.map(read_io).unwrap_or_default();
        if inputs.is_empty() && outputs.is_empty() {
            (inputs, outputs) = used_io(&project);
        }
        let mut symbols = BTreeMap::new();
        for p in &project.pous {
            for r in &p.rungs {
                for e in &r.elements {
                    if let (Some(d), Some(s)) = (&e.descriptor, &e.symbol) {
                        symbols.entry(d.clone()).or_insert(s.clone());
                    }
                }
            }
        }
        for p in inputs.iter().chain(outputs.iter()) {
            if let Some(s) = &p.symbol {
                symbols.insert(p.address.clone(), s.clone());
            }
        }
        let ain = analog_io(&project, xml, "%IW");
        let aout = analog_io(&project, xml, "%QW");
        let page = inject(render_project_html(&project, source));
        Live {
            sim: Simulator::new(project.clone()),
            project,
            manual: BTreeMap::new(),
            links: Vec::new(),
            analog_links: Vec::new(),
            paused: false,
            speed: 1,
            acc_ms: 0.0,
            inputs,
            outputs,
            ain,
            aout,
            analog: BTreeMap::new(),
            ranges: xml.map(read_analog_ranges).unwrap_or_default(),
            volts: xml.map(read_analog_voltage_ranges).unwrap_or_default(),
            symbols,
            source: source.to_string(),
            edit: None,
            page,
        }
    }

    /// Habilita la edición: `xml` es el texto actual, `path` el archivo donde guardar y `bom`
    /// indica si el original empezaba con BOM UTF-8 (se conserva al guardar).
    pub fn enable_edit(&mut self, xml: String, path: PathBuf, bom: bool) {
        self.edit = Some(EditState { xml, path, bom, dirty: false, history: Vec::new(), redo: Vec::new(), rev: 0 });
    }

    /// Archivo de personalización, junto al `.smbp`.
    fn config_path(&self) -> Option<PathBuf> {
        self.edit.as_ref().map(|e| e.path.with_file_name("smbp-ui.json"))
    }

    pub fn save_config(&self, body: &[u8]) -> Response {
        let Some(path) = self.config_path() else {
            return Response::err(400, "no se puede guardar la configuración de este archivo");
        };
        if !body.starts_with(b"{") || body.len() > MAX_CONFIG {
            return Response::err(400, "configuración inválida o demasiado grande");
        }
        match write_atomic(&path, body) {
            Ok(()) => Response::ok(),
            Err(e) => Response::err(500, &format!("no se pudo guardar: {e}")),
        }
    }

    /// Vuelve a leer el proyecto desde `xml` conservando lo que no depende del programa
    /// (entradas forzadas, enlaces, velocidad, estado de edición).
    fn reload(&mut self, xml: &str) -> Result<(), String> {
        let project = crate::parser::parse_str(xml).map_err(|e| e.to_string())?;
        let mut n = Live::new(project, &self.source, Some(xml));
        n.manual = std::mem::take(&mut self.manual);
        n.links = std::mem::take(&mut self.links);
        n.analog_links = std::mem::take(&mut self.analog_links);
        n.analog = std::mem::take(&mut self.analog);
        n.paused = self.paused;
        n.speed = self.speed;
        n.edit = self.edit.take();
        *self = n;
        Ok(())
    }

    fn commit(&mut self, xml: String, push: bool) -> Response {
        let old = self.edit.as_ref().map(|e| e.xml.clone()).unwrap_or_default();
        if let Err(m) = self.reload(&xml) {
            return Response::err(400, &m);
        }
        let Some(ed) = self.edit.as_mut() else { return Response::err(400, "edición no habilitada") };
        if push {
            ed.history.push(old);
            if ed.history.len() > 100 {
                ed.history.remove(0);
            }
            ed.redo.clear();
        }
        ed.xml = xml;
        ed.dirty = true;
        ed.rev += 1;
        Response::json(format!("{{\"ok\":true,\"rev\":{}}}", ed.rev))
    }

    fn api_edit(&mut self, q: &HashMap<String, String>) -> Response {
        let Some(ed) = self.edit.as_ref() else {
            return Response::err(400, "la edición no está habilitada (¿el archivo no es UTF-8?)");
        };
        let cur = ed.xml.clone();
        match q.get("op").map(String::as_str) {
            Some("undo") => {
                let prev = self.edit.as_mut().and_then(|e| {
                    let prev = e.history.pop()?;
                    e.redo.push(e.xml.clone());
                    Some(prev)
                });
                return match prev {
                    Some(p) => self.commit(p, false),
                    None => Response::err(400, "no hay nada para deshacer"),
                };
            }
            Some("redo") => {
                let next = self.edit.as_mut().and_then(|e| {
                    let next = e.redo.pop()?;
                    e.history.push(e.xml.clone());
                    Some(next)
                });
                return match next {
                    Some(n) => self.commit(n, false),
                    None => Response::err(400, "no hay nada para rehacer"),
                };
            }
            _ => {}
        }
        match build_op(q).and_then(|op| edit::apply(&cur, &op)) {
            Ok(x) => self.commit(x, true),
            Err(m) => Response::err(400, &m),
        }
    }

    fn api_save(&mut self, mode: &str) -> Response {
        let Some(ed) = self.edit.as_mut() else {
            return Response::err(400, "la edición no está habilitada");
        };
        let mut bytes = Vec::new();
        if ed.bom {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(ed.xml.as_bytes());
        let target = if mode == "overwrite" {
            let name = ed.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let bak = ed.path.with_file_name(format!("{name}.bak"));
            if !bak.exists() {
                if let Err(e) = std::fs::copy(&ed.path, &bak) {
                    return Response::err(500, &format!("no se pudo crear la copia de seguridad: {e}"));
                }
            }
            ed.path.clone()
        } else {
            let stem = ed.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = ed.path.extension().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "smbp".into());
            ed.path.with_file_name(format!("{stem}_editado.{ext}"))
        };
        if let Err(e) = write_atomic(&target, &bytes) {
            return Response::err(500, &format!("no se pudo guardar: {e}"));
        }
        ed.dirty = false;
        Response::json(format!("{{\"ok\":true,\"path\":{}}}", js(&target.display().to_string())))
    }

    /// Una línea por analógica con su rango, para mostrar al iniciar.
    pub fn analog_summary(&self) -> Vec<String> {
        let line = |a: &String| {
            let (lo, hi) = self.range(a);
            let origen = if self.ranges.contains_key(&a.to_ascii_uppercase()) {
                "del .smbp"
            } else {
                "por defecto, no se encontró en el .smbp"
            };
            format!("{a}: {lo} a {hi} ({origen})")
        };
        self.ain.iter().chain(self.aout.iter()).map(line).collect()
    }

    pub fn sim(&self) -> &Simulator {
        &self.sim
    }

    pub fn inputs(&self) -> &[IoPoint] {
        &self.inputs
    }

    pub fn outputs(&self) -> &[IoPoint] {
        &self.outputs
    }

    fn range(&self, a: &str) -> (i64, i64) {
        self.ranges.get(&a.to_ascii_uppercase()).copied().unwrap_or((0, 10000))
    }

    fn apply_inputs(&mut self) {
        let vals: Vec<(String, bool)> = self
            .inputs
            .iter()
            .map(|p| {
                let m = self.manual.get(&p.address).copied().unwrap_or(false);
                let l = self.links.iter().any(|(o, i)| i == &p.address && self.sim.bit(o));
                (p.address.clone(), m || l)
            })
            .collect();
        for (a, v) in vals {
            let _ = self.sim.write(&a, v as i64);
        }
        for a in self.ain.clone() {
            let v = self.analog.get(&a).copied().or_else(|| {
                let (input_min, input_max) = self.range(&a);
                let (output, _) = self.analog_links.iter().find(|(_, input)| input == &a)?;
                let (output_min, output_max) = self.range(output);
                let raw = self.sim.mem.word(output).clamp(output_min, output_max);
                if output_min == output_max {
                    Some(input_min)
                } else {
                    let scaled = input_min as i128
                        + (raw - output_min) as i128 * (input_max - input_min) as i128
                            / (output_max - output_min) as i128;
                    Some(scaled.clamp(input_min as i128, input_max as i128) as i64)
                }
            }).unwrap_or_else(|| self.range(&a).0);
            let _ = self.sim.write(&a, v);
        }
    }

    /// Avanza la simulación `real_ms` milisegundos de tiempo real (por la velocidad elegida).
    pub fn advance(&mut self, real_ms: f64) {
        if self.paused {
            return;
        }
        self.acc_ms += real_ms * self.speed as f64;
        let step = self.sim.scan_ms as f64;
        let mut n = 0;
        while self.acc_ms >= step && n < 500 {
            self.apply_inputs();
            self.sim.scan();
            self.acc_ms -= step;
            n += 1;
        }
        if n == 500 {
            self.acc_ms = 0.0;
        }
    }

    fn reset(&mut self) {
        self.sim = Simulator::new(self.project.clone());
        self.acc_ms = 0.0;
    }

    pub fn handle(&mut self, path: &str, query: &str) -> Response {
        let q = params(query);
        let get = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
        match path {
            "/" | "/index.html" => Response {
                status: 200,
                ctype: "text/html; charset=utf-8",
                body: self.page.clone(),
            },
            "/favicon.ico" => Response { status: 204, ctype: "text/plain", body: String::new() },
            "/api/config" => Response::json(
                self.config_path()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .unwrap_or_else(|| "{}".into()),
            ),
            "/api/info" => Response::json(self.info_json()),
            "/api/state" => Response::json(self.state_json()),
            "/api/set" => {
                let a = get("a");
                if !self.inputs.iter().any(|p| p.address == a) {
                    return Response::err(400, "entrada desconocida");
                }
                self.manual.insert(a.to_string(), get("v") == "1");
                Response::ok()
            }
            "/api/analog" => {
                let a = get("a");
                if !self.ain.iter().any(|x| x == a) {
                    return Response::err(400, "entrada analógica desconocida");
                }
                let (lo, hi) = self.range(a);
                match get("v").parse::<i64>() {
                    Ok(v) if (lo..=hi).contains(&v) => {
                        self.analog.insert(a.to_string(), v);
                    }
                    _ => return Response::err(400, &format!("valor inválido ({lo} a {hi})")),
                }
                Response::ok()
            }
            "/api/analog-clear" => {
                let a = get("a");
                if !self.ain.iter().any(|x| x == a) {
                    return Response::err(400, "entrada analógica desconocida");
                }
                self.analog.remove(a);
                Response::ok()
            }
            "/api/edit" => self.api_edit(&q),
            "/api/save" => self.api_save(get("mode")),
            "/api/link" => {
                let (o, i) = (get("out"), get("in"));
                if !self.outputs.iter().any(|p| p.address == o)
                    || !self.inputs.iter().any(|p| p.address == i)
                {
                    return Response::err(400, "salida o entrada desconocida");
                }
                let l = (o.to_string(), i.to_string());
                if !self.links.contains(&l) {
                    self.links.push(l);
                }
                Response::ok()
            }
            "/api/unlink" => {
                let l = (get("out").to_string(), get("in").to_string());
                self.links.retain(|x| x != &l);
                Response::ok()
            }
            "/api/analog-link" => {
                let (o, i) = (get("out"), get("in"));
                if !self.aout.iter().any(|a| a == o) || !self.ain.iter().any(|a| a == i) {
                    return Response::err(400, "salida o entrada analógica desconocida");
                }
                let link = (o.to_string(), i.to_string());
                self.analog_links.retain(|(_, input)| input != i);
                self.analog.remove(i);
                self.analog_links.push(link);
                Response::ok()
            }
            "/api/analog-unlink" => {
                let link = (get("out").to_string(), get("in").to_string());
                self.analog_links.retain(|x| x != &link);
                Response::ok()
            }
            "/api/ctl" => {
                match get("cmd") {
                    "pause" => self.paused = true,
                    "play" => self.paused = false,
                    "reset" => self.reset(),
                    "speed" => match get("v").parse::<u32>() {
                        Ok(v) if (1..=1000).contains(&v) => self.speed = v,
                        _ => return Response::err(400, "velocidad inválida"),
                    },
                    _ => return Response::err(400, "comando desconocido"),
                }
                Response::ok()
            }
            _ => Response::err(404, "no encontrado"),
        }
    }

    fn info_json(&self) -> String {
        let io = |v: &[IoPoint]| {
            v.iter()
                .map(|p| {
                    format!(
                        "{{\"a\":{},\"s\":{},\"c\":{}}}",
                        js(&p.address),
                        js(p.symbol.as_deref().unwrap_or("")),
                        js(p.comment.as_deref().unwrap_or(""))
                    )
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let syms = self
            .symbols
            .iter()
            .map(|(k, v)| format!("{}:{}", js(k), js(v)))
            .collect::<Vec<_>>()
            .join(",");
        let names = |v: &[String]| {
            v.iter()
                .map(|a| {
                    let (lo, hi) = self.range(a);
                    let (vmin, vmax) = self
                        .volts
                        .get(a)
                        .map(|(lo, hi)| (lo.to_string(), hi.to_string()))
                        .unwrap_or_else(|| ("null".into(), "null".into()));
                    format!(
                        "{{\"a\":{},\"s\":{},\"min\":{lo},\"max\":{hi},\"vmin\":{vmin},\"vmax\":{vmax}}}",
                        js(a),
                        js(self.symbols.get(a).map(String::as_str).unwrap_or(""))
                    )
                })
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut layout = Vec::new();
        for (pi, pou) in self.project.pous.iter().enumerate() {
            for r in &pou.rungs {
                let els: Vec<String> = r
                    .elements
                    .iter()
                    .map(|e| {
                        format!(
                            "[{},{},{},{},{},{},{},{},{}]",
                            e.row,
                            e.col,
                            js(e.kind.xml_name()),
                            js(e.descriptor.as_deref().unwrap_or("")),
                            js(e.expression.as_deref().unwrap_or("")),
                            e.conn.left as u8,
                            e.conn.right as u8,
                            e.conn.up as u8,
                            e.conn.down as u8
                        )
                    })
                    .collect();
                layout.push(format!("\"{}-{}\":[{}]", pi, r.index, els.join(",")));
            }
        }
        let pous: Vec<String> = self.project.pous.iter().map(|p| js(&p.name)).collect();
        let drums = self.project.drums.iter().map(|d| {
            let bits = (0..16).map(|i| {
                let bit = d.bits.iter().find(|b| b.index == i);
                let output = bit.and_then(|b| b.output.as_deref()).unwrap_or("");
                let states = (0..8).map(|step| match bit.and_then(|b| b.steps.get(step)) {
                    Some(StepState::On) => "true",
                    _ => "false",
                }).collect::<Vec<_>>().join(",");
                format!("{{\"output\":{},\"steps\":[{}]}}", js(output), states)
            }).collect::<Vec<_>>().join(",");
            format!("{{\"a\":{},\"count\":{},\"bits\":[{}]}}", js(&d.address), d.steps_number.unwrap_or(8), bits)
        }).collect::<Vec<_>>().join(",");
        let timers = self.project.timers.iter().map(|t| {
            format!("{}:[{},{},{}]", js(&t.address), t.preset.unwrap_or(0), js(t.base.as_deref().unwrap_or("OneSecond")), js(&t.kind))
        });
        let counters = self.project.counters.iter().map(|c| format!("{}:[{}]", js(&c.address), c.preset.unwrap_or(0)));
        let blocks = timers.chain(counters).collect::<Vec<_>>().join(",");
        format!(
            "{{\"blocks\":{{{blocks}}},\"inputs\":[{}],\"outputs\":[{}],\"ain\":[{}],\"aout\":[{}],\"symbols\":{{{}}},\"edit\":{},\"rev\":{},\"pous\":[{}],\"layout\":{{{}}},\"drums\":[{}]}}",
            io(&self.inputs),
            io(&self.outputs),
            names(&self.ain),
            names(&self.aout),
            syms,
            self.edit.is_some(),
            self.edit.as_ref().map(|e| e.rev).unwrap_or(0),
            pous.join(","),
            layout.join(","),
            drums
        )
    }

    pub fn state_json(&self) -> String {
        let mut s = String::new();
        let _ = write!(
            s,
            "{{\"t\":{},\"scans\":{},\"paused\":{},\"speed\":{},\"rev\":{},\"dirty\":{},\"can_undo\":{},\"can_redo\":{},\"in\":[",
            self.sim.time_ms,
            self.sim.scans,
            self.paused,
            self.speed,
            self.edit.as_ref().map(|e| e.rev).unwrap_or(0),
            self.edit.as_ref().map(|e| e.dirty).unwrap_or(false),
            self.edit.as_ref().map(|e| !e.history.is_empty()).unwrap_or(false),
            self.edit.as_ref().map(|e| !e.redo.is_empty()).unwrap_or(false)
        );
        let ins: Vec<String> = self
            .inputs
            .iter()
            .map(|p| {
                let m = self.manual.get(&p.address).copied().unwrap_or(false);
                let l = self.links.iter().any(|(o, i)| i == &p.address && self.sim.bit(o));
                format!("[{},{},{}]", m as u8, l as u8, self.sim.bit(&p.address) as u8)
            })
            .collect();
        s.push_str(&ins.join(","));
        s.push_str("],\"out\":[");
        let outs: Vec<String> = self
            .outputs
            .iter()
            .map(|p| (self.sim.bit(&p.address) as u8).to_string())
            .collect();
        s.push_str(&outs.join(","));
        let words = |v: &[String]| {
            v.iter().map(|a| self.sim.mem.word(a).to_string()).collect::<Vec<_>>().join(",")
        };
        let ain_manual = self
            .ain
            .iter()
            .map(|a| (self.analog.contains_key(a) as u8).to_string())
            .collect::<Vec<_>>()
            .join(",");
        let _ = write!(
            s,
            "],\"ain\":[{}],\"ain_manual\":[{}],\"aout\":[{}]",
            words(&self.ain),
            ain_manual,
            words(&self.aout)
        );
        s.push_str(",\"links\":[");
        let links: Vec<String> = self
            .links
            .iter()
            .map(|(o, i)| format!("[{},{}]", js(o), js(i)))
            .collect();
        s.push_str(&links.join(","));
        s.push_str("],\"alinks\":[");
        let analog_links: Vec<String> = self
            .analog_links
            .iter()
            .map(|(o, i)| format!("[{},{}]", js(o), js(i)))
            .collect();
        s.push_str(&analog_links.join(","));
        s.push_str("],\"mem\":[");
        let mem: Vec<String> = self
            .sim
            .mem
            .dump()
            .into_iter()
            .filter(|(k, _)| !k.starts_with("%I") && !k.starts_with("%Q"))
            .map(|(k, v)| format!("[{},{}]", js(&k), v))
            .collect();
        s.push_str(&mem.join(","));
        s.push_str("],\"reals\":[");
        let reals: Vec<String> = self
            .sim
            .mem
            .real_dump()
            .into_iter()
            .map(|(k, v)| format!("[{},{}]", js(&k), v))
            .collect();
        s.push_str(&reals.join(","));
        s.push_str("],\"tm\":[");
        let tms: Vec<String> = self
            .project
            .timers
            .iter()
            .map(|t| {
                let st = self.sim.timer_state(&t.address);
                let pr = self.sim.read(&format!("{}.P", t.address)).unwrap_or(0);
                format!(
                    "[{},{},{},{}]",
                    js(&t.address),
                    st.map(|x| x.value).unwrap_or(0),
                    pr,
                    st.map(|x| x.q).unwrap_or(false) as u8
                )
            })
            .collect();
        s.push_str(&tms.join(","));
        s.push_str("],\"ct\":[");
        let cts: Vec<String> = self
            .project
            .counters
            .iter()
            .map(|c| {
                let st = self.sim.counter_state(&c.address);
                let pr = self.sim.read(&format!("{}.P", c.address)).unwrap_or(0);
                format!(
                    "[{},{},{},{}]",
                    js(&c.address),
                    st.map(|x| x.value).unwrap_or(0),
                    pr,
                    st.map(|x| x.d).unwrap_or(false) as u8
                )
            })
            .collect();
        s.push_str(&cts.join(","));
        s.push_str("],\"dr\":[");
        let drs: Vec<String> = self
            .project
            .drums
            .iter()
            .map(|d| {
                let st = self.sim.drum_state(&d.address);
                let total = d.steps_number.unwrap_or(1);
                format!(
                    "[{},{},{},{}]",
                    js(&d.address),
                    st.map(|x| x.step).unwrap_or(0),
                    total,
                    st.map(|x| x.f).unwrap_or(false) as u8
                )
            })
            .collect();
        s.push_str(&drs.join(","));
        s.push_str("],\"rungs\":{");
        let mut rungs: Vec<String> = Vec::new();
        for (pi, pou) in self.project.pous.iter().enumerate() {
            for r in &pou.rungs {
                if let Some(nodes) = self.sim.rung_nodes(pi, r.index) {
                    let mut on: Vec<&(usize, usize)> =
                        nodes.iter().filter(|(_, v)| **v).map(|(k, _)| k).collect();
                    on.sort();
                    let list: Vec<String> =
                        on.iter().map(|(r, c)| format!("\"{r},{c}\"")).collect();
                    rungs.push(format!("\"{}-{}\":[{}]", pi, r.index, list.join(",")));
                }
            }
        }
        s.push_str(&rungs.join(","));
        s.push_str("},\"errors\":[");
        let errs: Vec<String> = self.sim.errors.iter().map(|e| js(e)).collect();
        s.push_str(&errs.join(","));
        s.push_str("]}");
        s
    }
}

fn build_op(q: &HashMap<String, String>) -> Result<edit::Op, String> {
    let g = |k: &str| q.get(k).map(String::as_str).unwrap_or("");
    let n = |k: &str| g(k).parse::<usize>().map_err(|_| format!("falta o es inválido «{k}»"));
    let opt = |k: &str| q.get(k).cloned();
    let tri = |k: &str| match g(k) {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    if g("op") == "drum_config" {
        let steps = n("steps")?;
        let outputs = (0..16).map(|i| g(&format!("output{i}")).to_string()).collect();
        let masks = (0..16).map(|i| {
            (0..8).fold(0u8, |mask, step| if g(&format!("b{i}s{step}")) == "1" { mask | (1 << step) } else { mask })
        }).collect();
        return Ok(edit::Op::ConfigureDrum { address: g("addr").to_string(), steps, outputs, masks });
    }
    if g("op") == "block_config" {
        let preset = g("preset").parse().map_err(|_| "preset inválido (0 a 9999)".to_string())?;
        return Ok(edit::Op::ConfigureBlock { address: g("addr").to_string(), preset, base: g("base").to_string(), kind: g("type").to_string() });
    }
    let pou = n("pou")?;
    Ok(match g("op") {
        "addrung" => edit::Op::AddRung { pou },
        "delrung" => edit::Op::DelRung { pou, rung: n("rung")? },
        "delete" => edit::Op::Delete { pou, rung: n("rung")?, row: n("row")?, col: n("col")? },
        "vlink" => edit::Op::VLink { pou, rung: n("rung")?, row: n("row")?, col: n("col")? },
        "wire" => {
            let rung = n("rung")?;
            let mut segs = Vec::new();
            for part in g("segs").split(';').filter(|p| !p.is_empty()) {
                let bits: Vec<&str> = part.split(':').collect();
                match bits.as_slice() {
                    ["h", r, c, l, rr] => segs.push(edit::WireSeg::H {
                        row: r.parse().map_err(|_| format!("tramo inválido: {part}"))?,
                        col: c.parse().map_err(|_| format!("tramo inválido: {part}"))?,
                        left: *l == "1",
                        right: *rr == "1",
                    }),
                    ["v", r, c] => segs.push(edit::WireSeg::V {
                        row: r.parse().map_err(|_| format!("tramo inválido: {part}"))?,
                        col: c.parse().map_err(|_| format!("tramo inválido: {part}"))?,
                    }),
                    _ => return Err(format!("tramo inválido: {part}")),
                }
            }
            edit::Op::Wire { pou, rung, segs }
        }
        "place" => edit::Op::Place {
            pou,
            rung: n("rung")?,
            row: n("row")?,
            col: n("col")?,
            kind: g("kind").to_string(),
            descriptor: opt("desc"),
            expression: opt("expr"),
        },
        "set" => edit::Op::Set {
            pou,
            rung: n("rung")?,
            row: n("row")?,
            col: n("col")?,
            descriptor: opt("desc"),
            expression: opt("expr"),
            left: tri("left"),
            right: tri("right"),
        },
        _ => return Err("operación desconocida".into()),
    })
}

fn inject(page: String) -> String {
    let page = page.replacen("</style>", &format!("{CSS}{THEME}</style>"), 1);
    page.replacen(
        "</main></body></html>",
        &format!("</main><aside id=\"live\"></aside><script>{JS}</script><script>{CUSTOM}</script></body></html>"),
        1,
    )
}

/// Cadena JSON con escapes.
pub fn js(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn params(q: &str) -> HashMap<String, String> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (url_decode(k), url_decode(v)),
            None => (url_decode(p), String::new()),
        })
        .collect()
}

// --- servidor --------------------------------------------------------------

/// Levanta el servidor y el reloj de simulación. Bloquea hasta que falle el `accept`.
pub fn serve(live: Arc<Mutex<Live>>, listener: TcpListener) {
    {
        let l = live.clone();
        thread::spawn(move || {
            let mut last = Instant::now();
            loop {
                thread::sleep(Duration::from_millis(5));
                let now = Instant::now();
                let dt = now.duration_since(last).as_secs_f64() * 1000.0;
                last = now;
                l.lock().unwrap_or_else(|e| e.into_inner()).advance(dt);
            }
        });
    }
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let l = live.clone();
        thread::spawn(move || handle_conn(stream, l));
    }
}

fn write_atomic(target: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "smbp".into());
    let tmp = target.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    if let Err(e) = std::fs::rename(&tmp, target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Comprueba que el valor de `Host` sea exactamente `127.0.0.1` o `localhost` (con puerto opcional).
pub fn is_local_host(raw: &str) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    let host = match h.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => h.as_str(),
    };
    matches!(host, "127.0.0.1" | "localhost")
}

fn is_local_origin(raw: &str) -> bool {
    let s = raw.trim().to_ascii_lowercase();
    let rest = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or("");
    let authority = rest.split('/').next().unwrap_or("");
    is_local_host(authority)
}

fn handle_conn(mut stream: TcpStream, live: Arc<Mutex<Live>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 32 * 1024 {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let text = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let mut host_ok = false;
    let mut origin_ok = true;
    let mut fetch_site_ok = true;
    for l in lines {
        if let Some((name, val)) = l.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "host" => host_ok = is_local_host(val),
                "origin" => origin_ok = is_local_origin(val),
                "sec-fetch-site" => {
                    let v = val.trim().to_ascii_lowercase();
                    fetch_site_ok = matches!(v.as_str(), "same-origin" | "none");
                }
                _ => {}
            }
        }
    }
    let resp = if !host_ok {
        Response::err(403, "host no permitido")
    } else if method != "GET" && method != "POST" {
        Response::err(405, "método no permitido")
    } else if method == "POST" && (!origin_ok || !fetch_site_ok) {
        Response::err(403, "origen no permitido")
    } else {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let read_only = matches!(path, "/" | "/index.html" | "/favicon.ico" | "/api/info" | "/api/state" | "/api/config");
        if method == "GET" && !read_only {
            Response::err(405, "esta acción requiere POST")
        } else if method == "POST" && path == "/api/config" {
            // El cuerpo puede llegar en varios paquetes: leer hasta completar Content-Length.
            let start = buf.windows(4).position(|w| w == b"\r\n\r\n").map_or(buf.len(), |i| i + 4);
            let len = text
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                .unwrap_or(0)
                .min(MAX_CONFIG + 1);
            let mut body = buf[start..].to_vec();
            while body.len() < len {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => body.extend_from_slice(&chunk[..n]),
                }
            }
            if body.len() != len {
                Response::err(400, "pedido incompleto")
            } else {
                live.lock().unwrap_or_else(|e| e.into_inner()).save_config(&body)
            }
        } else {
            live.lock().unwrap_or_else(|e| e.into_inner()).handle(path, query)
        }
    };
    let reason = match resp.status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        resp.status,
        reason,
        resp.ctype,
        resp.body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(resp.body.as_bytes());
}

/// Texto del XML si el archivo es UTF-8 (con o sin BOM).
pub fn xml_text(bytes: &[u8]) -> Option<String> {
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(b.to_vec()).ok()
}
