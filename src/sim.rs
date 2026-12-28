//! Simulador: ejecuta el ladder scan a scan.
//!
//! Cada rung se evalúa como flujo de energía sobre la grilla, de izquierda a
//! derecha. Cada celda tiene un **nodo de salida** (su borde derecho) que vale
//! `true` si le llega energía; los nodos de una misma columna unidos por
//! tramos verticales (`Up`/`Down`) forman una rama en paralelo y se combinan
//! con OR. Las escrituras a memoria son inmediatas, así que un rung ve lo que
//! escribieron los anteriores dentro del mismo scan.
//!
//! Bits de sistema soportados: `%S0`, `%S1`, `%S13` (sólo el primer scan) y
//! los relojes `%S4` (10 ms), `%S5` (100 ms), `%S6` (1 s), `%S7` (1 min),
//! ondas cuadradas con 50 % de ciclo útil.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::blocks::*;
use crate::expr::{self, Env, Expr, Stmt};
use crate::memory::*;
use crate::model::*;

struct ElemPlan {
    kind: ElementKind,
    row: usize,
    col: usize,
    out_col: usize,
    conn: Connections,
    descriptor: Option<String>,
    cond: Option<Expr>,
    stmt: Option<Stmt>,
}

struct RungPlan {
    pou: usize,
    rung: usize,
    elems: Vec<ElemPlan>,
    vsegs: BTreeSet<(usize, usize)>,
    /// Nodos que alimentan hacia la derecha (el elemento tiene `Right` o es pin de bloque).
    drive: HashSet<(usize, usize)>,
    cols: usize,
}

pub struct Simulator {
    project: Project,
    plans: Vec<RungPlan>,
    pub mem: Memory,
    timers: HashMap<String, TimerState>,
    counters: HashMap<String, CounterState>,
    drums: HashMap<String, DrumState>,
    presets: HashMap<String, u32>,
    edges: HashMap<(usize, usize), bool>,
    /// Milisegundos que avanza el reloj en cada scan.
    pub scan_ms: u64,
    pub time_ms: u64,
    pub scans: u64,
    /// Problemas encontrados (expresiones inválidas, operandos desconocidos...), sin repetir.
    pub errors: Vec<String>,
    nodes: Vec<HashMap<(usize, usize), bool>>,
    in_scan: bool,
    pending_outputs: HashMap<String, bool>,
    pending_word_outputs: HashMap<String, i64>,
}

impl Simulator {
    pub fn new(project: Project) -> Self {
        let mut errors = Vec::new();
        let mut plans = Vec::new();
        for (pi, pou) in project.pous.iter().enumerate() {
            for rung in &pou.rungs {
                plans.push(build_plan(pi, pou, rung, &mut errors));
            }
        }
        let n = plans.len();
        Simulator {
            project,
            plans,
            mem: Memory::new(),
            timers: HashMap::new(),
            counters: HashMap::new(),
            drums: HashMap::new(),
            presets: HashMap::new(),
            edges: HashMap::new(),
            scan_ms: 10,
            time_ms: 0,
            scans: 0,
            errors,
            nodes: vec![HashMap::new(); n],
            in_scan: false,
            pending_outputs: HashMap::new(),
            pending_word_outputs: HashMap::new(),
        }
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Un scan completo: todos los POU y rungs en orden.
    pub fn scan(&mut self) {
        self.in_scan = true;
        self.pending_outputs.clear();
        self.pending_word_outputs.clear();
        let plans = std::mem::take(&mut self.plans);
        let mut all = Vec::with_capacity(plans.len());
        for (pi, plan) in plans.iter().enumerate() {
            all.push(self.scan_rung(pi, plan));
        }
        self.plans = plans;
        self.nodes = all;
        self.in_scan = false;
        for (address, value) in std::mem::take(&mut self.pending_outputs) {
            self.mem.set_bit(&address, value);
        }
        for (address, value) in std::mem::take(&mut self.pending_word_outputs) {
            self.mem.set_word(&address, value);
        }
        self.time_ms += self.scan_ms;
        self.scans += 1;
    }

    pub fn scan_n(&mut self, n: u64) {
        for _ in 0..n {
            self.scan();
        }
    }

    /// Corre scans hasta que el reloj avance `ms`.
    pub fn run_ms(&mut self, ms: u64) {
        let end = self.time_ms + ms;
        while self.time_ms < end {
            self.scan();
        }
    }

    pub fn bit(&self, addr: &str) -> bool {
        self.read(addr).map(|v| v != 0).unwrap_or(false)
    }

    pub fn timer_state(&self, addr: &str) -> Option<&TimerState> {
        self.timers.get(&normalize(addr))
    }

    pub fn counter_state(&self, addr: &str) -> Option<&CounterState> {
        self.counters.get(&normalize(addr))
    }

    pub fn drum_state(&self, addr: &str) -> Option<&DrumState> {
        self.drums.get(&normalize(addr))
    }

    /// Energía de cada nodo `(fila, columna de salida)` del rung en el último scan.
    pub fn rung_nodes(&self, pou: usize, rung: usize) -> Option<&HashMap<(usize, usize), bool>> {
        let i = self
            .plans
            .iter()
            .position(|p| p.pou == pou && p.rung == rung)?;
        self.nodes.get(i)
    }

    /// Escribe un operando (`%I0.0`, `%MW3`, `%MW3:X2`, `%C0.P`...).
    pub fn write(&mut self, operand: &str, v: i64) -> Result<(), String> {
        match parse_operand(operand).ok_or_else(|| format!("operando no válido: {operand}"))? {
            Operand::Bit(a) if self.in_scan && a.starts_with("%Q") => {
                self.pending_outputs.insert(a, v != 0);
            }
            Operand::Bit(a) => self.mem.set_bit(&a, v != 0),
            Operand::Word(a) => {
                let (w, _) = wrap_word(&a, v);
                if self.in_scan && a.starts_with("%QW") {
                    self.pending_word_outputs.insert(a, w);
                } else {
                    self.mem.set_word(&a, w);
                }
            }
            Operand::Real(a) => self.mem.set_real(&a, v as f64)?,
            Operand::WordBit(a, n) => {
                if self.in_scan && a.starts_with("%QW") {
                    let cur = self
                        .pending_word_outputs
                        .get(&a)
                        .copied()
                        .unwrap_or_else(|| self.mem.word(&a));
                    let mask = 1i64 << n;
                    let nw = if v != 0 { cur | mask } else { cur & !mask };
                    let (nw, _) = wrap_word(&a, nw);
                    self.pending_word_outputs.insert(a, nw);
                } else {
                    self.mem.set_word_bit(&a, n, v != 0);
                }
            }
            Operand::Field(kind, a, f) => match (kind, f.as_str()) {
                (_, "P") => {
                    self.presets.insert(a, v.clamp(0, COUNTER_MAX as i64) as u32);
                }
                (FbKind::Counter, "V") => {
                    self.counters.entry(a).or_default().value =
                        v.clamp(0, COUNTER_MAX as i64) as u32;
                }
                _ => return Err(format!("no se puede escribir {operand}")),
            },
        }
        Ok(())
    }

    pub fn write_real(&mut self, operand: &str, v: f64) -> Result<(), String> {
        match parse_operand(operand).ok_or_else(|| format!("operando no válido: {operand}"))? {
            Operand::Real(a) => self.mem.set_real(&a, v),
            _ if v.is_finite() && v >= i64::MIN as f64 && v <= i64::MAX as f64 => self.write(operand, v as i64),
            _ => Err(format!("valor real fuera del rango para {operand}: {v}")),
        }
    }

    fn note(&mut self, msg: String) {
        if self.errors.len() < 200 && !self.errors.contains(&msg) {
            self.errors.push(msg);
        }
    }

    fn timer_preset(&self, addr: &str) -> u64 {
        match self.presets.get(addr) {
            Some(p) => *p as u64,
            None => self
                .project
                .timer(addr)
                .and_then(|t| t.preset)
                .unwrap_or(0) as u64,
        }
    }

    fn counter_preset(&self, addr: &str) -> u32 {
        self.presets
            .get(addr)
            .copied()
            .or_else(|| self.project.counter(addr).and_then(|c| c.preset))
            .unwrap_or(0)
    }

    fn read_bit(&self, a: &str) -> bool {
        let clock = |period: u64| {
            if period <= self.scan_ms {
                // Evita que el bit quede fijo cuando scan_ms es múltiplo o >= al período.
                self.scans % 2 == 0
            } else {
                (self.time_ms % period) < period / 2
            }
        };
        match a {
            "%S0" | "%S1" | "%S13" => self.scans == 0,
            "%S4" => clock(10),
            "%S5" => clock(100),
            "%S6" => clock(1_000),
            "%S7" => clock(60_000),
            _ => self.mem.bit(a),
        }
    }

    fn read_field(&self, kind: FbKind, addr: &str, field: &str) -> Result<i64, String> {
        match kind {
            FbKind::Timer => {
                let t = self.timers.get(addr);
                match field {
                    "V" => Ok(t.map(|t| t.value as i64).unwrap_or(0)),
                    "Q" => Ok(t.map(|t| t.q as i64).unwrap_or(0)),
                    "P" => Ok(self.timer_preset(addr) as i64),
                    _ => Err(format!("campo no soportado: {addr}.{field}")),
                }
            }
            FbKind::Counter => {
                let c = self.counters.get(addr);
                match field {
                    "V" => Ok(c.map(|c| c.value as i64).unwrap_or(0)),
                    "E" => Ok(c.map(|c| c.e as i64).unwrap_or(0)),
                    "D" => Ok(c.map(|c| c.d as i64).unwrap_or(0)),
                    "F" => Ok(c.map(|c| c.f as i64).unwrap_or(0)),
                    "P" => Ok(self.counter_preset(addr) as i64),
                    _ => Err(format!("campo no soportado: {addr}.{field}")),
                }
            }
            FbKind::Drum => {
                let d = self.drums.get(addr);
                match field {
                    "S" => Ok(d.map(|d| d.step as i64).unwrap_or(0)),
                    "F" => Ok(d.map(|d| d.f as i64).unwrap_or(0)),
                    _ => Err(format!("campo no soportado: {addr}.{field}")),
                }
            }
        }
    }

    fn scan_rung(&mut self, pi: usize, plan: &RungPlan) -> HashMap<(usize, usize), bool> {
        let mut nodes: HashMap<(usize, usize), bool> = HashMap::new();
        for oc in 0..plan.cols {
            let mut contrib: Vec<(usize, bool)> = Vec::new();
            for (ei, e) in plan.elems.iter().enumerate().filter(|(_, e)| e.out_col == oc) {
                self.eval_elem(pi, ei, e, plan, &nodes, &mut contrib);
            }

            // Ramas en paralelo: filas unidas por tramos verticales se combinan con OR.
            let mut vals: HashMap<usize, bool> = HashMap::new();
            for (r, v) in contrib {
                *vals.entry(r).or_insert(false) |= v;
            }
            let mut rows: BTreeSet<usize> = vals.keys().copied().collect();
            for &(r, c) in &plan.vsegs {
                if c == oc {
                    rows.insert(r);
                    rows.insert(r + 1);
                }
            }
            let rows: Vec<usize> = rows.into_iter().collect();
            let mut i = 0;
            while i < rows.len() {
                let mut j = i;
                while j + 1 < rows.len()
                    && rows[j + 1] == rows[j] + 1
                    && plan.vsegs.contains(&(rows[j], oc))
                {
                    j += 1;
                }
                let any = rows[i..=j]
                    .iter()
                    .any(|r| vals.get(r).copied().unwrap_or(false));
                for r in &rows[i..=j] {
                    nodes.insert((*r, oc), any);
                }
                i = j + 1;
            }
        }
        nodes
    }

    fn eval_elem(
        &mut self,
        pi: usize,
        ei: usize,
        e: &ElemPlan,
        plan: &RungPlan,
        nodes: &HashMap<(usize, usize), bool>,
        contrib: &mut Vec<(usize, bool)>,
    ) {
        let ctx = format!("POU {} rung {}", plan.pou, plan.rung);
        // Energía que llega a la fila `row` por el borde izquierdo de la columna `e.col`.
        let feed = |row: usize| -> bool {
            if e.col == 0 {
                true
            } else {
                plan.drive.contains(&(row, e.col - 1))
                    && nodes.get(&(row, e.col - 1)).copied().unwrap_or(false)
            }
        };
        let input = e.conn.left && feed(e.row);

        match &e.kind {
            ElementKind::Line | ElementKind::VerticalLine => contrib.push((e.row, input)),
            k if k.is_contact() => {
                let cur = match &e.descriptor {
                    Some(d) => match self.read(d) {
                        Ok(v) => v != 0,
                        Err(m) => {
                            self.note(format!("{ctx}: {m}"));
                            false
                        }
                    },
                    None => false,
                };
                let prev = self.edges.insert((pi, ei), cur).unwrap_or(false);
                let pass = match k {
                    ElementKind::NormalContact => cur,
                    ElementKind::NegatedContact => !cur,
                    ElementKind::RisingEdge => cur && !prev,
                    _ => !cur && prev,
                };
                contrib.push((e.row, input && pass));
            }
            k if k.is_coil() => {
                if let Some(d) = &e.descriptor {
                    let new = match k {
                        ElementKind::Coil => Some(input),
                        ElementKind::NegatedCoil => Some(!input),
                        ElementKind::SetCoil => input.then_some(true),
                        _ => input.then_some(false),
                    };
                    if let Some(v) = new {
                        if let Err(m) = self.write(d, v as i64) {
                            self.note(format!("{ctx}: {m}"));
                        }
                    }
                }
            }
            ElementKind::Comparison => {
                let mut pass = false;
                if input {
                    if let Some(c) = &e.cond {
                        match expr::eval(c, &*self) {
                            Ok(v) => pass = v != 0,
                            Err(m) => self.note(format!("{ctx}: {m}")),
                        }
                    }
                }
                contrib.push((e.row, pass));
            }
            ElementKind::Operation => {
                if input {
                    if let Some(s) = &e.stmt {
                        self.exec(s, &ctx);
                    }
                }
            }
            ElementKind::Timer => {
                let addr = e.descriptor.clone().unwrap_or_default();
                let cfg = self.project.timer(&addr);
                let kind = TimerKind::from_cfg(cfg.map(|t| t.kind.as_str()).unwrap_or("TON"));
                let base = base_ms(cfg.and_then(|t| t.base.as_deref()));
                let preset = self.timer_preset(&addr);
                let dt = self.scan_ms;
                let q = self
                    .timers
                    .entry(addr)
                    .or_default()
                    .update(kind, preset, base, input, dt);
                contrib.push((e.row, q));
            }
            ElementKind::Counter => {
                let addr = e.descriptor.clone().unwrap_or_default();
                let pin = |k: usize| -> bool {
                    if e.col == 0 {
                        k == 0 && e.conn.left
                    } else {
                        feed(e.row + k)
                    }
                };
                let (r, s, cu, cd) = (pin(0), pin(1), pin(2), pin(3));
                let preset = self.counter_preset(&addr);
                let c = self.counters.entry(addr).or_default();
                c.update(preset, r, s, cu, cd);
                contrib.push((e.row, c.e));
                contrib.push((e.row + 1, c.d));
                contrib.push((e.row + 2, c.f));
            }
            ElementKind::Drum => {
                let addr = e.descriptor.clone().unwrap_or_default();
                let (r, u) = if e.col == 0 {
                    (e.conn.left, false)
                } else {
                    (feed(e.row), feed(e.row + 1))
                };
                let steps = self
                    .project
                    .drum(&addr)
                    .and_then(|d| d.steps_number)
                    .unwrap_or(1);
                let st = self.drums.entry(addr.clone()).or_default();
                let write_outputs = st.update(steps, r, u);
                let (step, f) = (st.step, st.f);
                if write_outputs {
                    let writes: Vec<(String, bool)> = self
                        .project
                        .drum(&addr)
                        .map(|d| {
                            d.bits
                                .iter()
                                .filter_map(|b| {
                                    b.output
                                        .clone()
                                        .map(|o| (o, drum_step_on(&b.steps, step)))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    for (o, v) in writes {
                        if let Err(m) = self.write(&o, v as i64) {
                            self.note(format!("{ctx}: {m}"));
                        }
                    }
                }
                contrib.push((e.row, f));
            }
            ElementKind::Other(n) => {
                self.note(format!("{ctx}: elemento no soportado por el simulador: {n}"));
            }
            _ => {}
        }
    }

    fn exec(&mut self, s: &Stmt, ctx: &str) {
        let res = match s {
            Stmt::Assign(dest, e) if expr::has_real(e) || matches!(parse_operand(dest), Some(Operand::Real(_))) => expr::eval_real(e, &*self).and_then(|v| self.write_real(dest, v)),
            Stmt::Assign(dest, e) => expr::eval(e, &*self).and_then(|v| self.write(dest, v)),
            Stmt::Inc(d) if matches!(parse_operand(d), Some(Operand::Real(_))) => self.read_real(d).and_then(|v| self.write_real(d, v + 1.0)),
            Stmt::Dec(d) if matches!(parse_operand(d), Some(Operand::Real(_))) => self.read_real(d).and_then(|v| self.write_real(d, v - 1.0)),
            Stmt::Inc(d) => self.read(d).and_then(|v| self.write(d, v + 1)),
            Stmt::Dec(d) => self.read(d).and_then(|v| self.write(d, v - 1)),
        };
        if let Err(m) = res {
            self.note(format!("{ctx}: {m}"));
        }
    }
}

impl Env for Simulator {
    fn read(&self, operand: &str) -> Result<i64, String> {
        match parse_operand(operand).ok_or_else(|| format!("operando no válido: {operand}"))? {
            Operand::Bit(a) => Ok(self.read_bit(&a) as i64),
            Operand::Word(a) => Ok(self.mem.word(&a)),
            Operand::Real(a) => Ok(self.mem.real(&a) as i64),
            Operand::WordBit(a, n) => Ok(self.mem.word_bit(&a, n) as i64),
            Operand::Field(kind, a, f) => self.read_field(kind, &a, &f),
        }
    }

    fn read_real(&self, operand: &str) -> Result<f64, String> {
        match parse_operand(operand).ok_or_else(|| format!("operando no válido: {operand}"))? {
            Operand::Real(a) => Ok(self.mem.real(&a)),
            _ => self.read(operand).map(|v| v as f64),
        }
    }
}

fn build_plan(pi: usize, pou: &Pou, rung: &Rung, errors: &mut Vec<String>) -> RungPlan {
    let mut elems: Vec<ElemPlan> = Vec::new();
    let mut vsegs = BTreeSet::new();
    let mut drive = HashSet::new();
    for e in &rung.elements {
        let oc = e.out_col();
        let mut cond = None;
        let mut stmt = None;
        if let Some(x) = &e.expression {
            let ctx = format!("POU '{}' rung {}", pou.name, rung.index);
            match e.kind {
                ElementKind::Comparison => match expr::parse_expr(x) {
                    Ok(v) => cond = Some(v),
                    Err(m) => errors.push(format!("{ctx}: «{x}»: {m}")),
                },
                ElementKind::Operation => match expr::parse_stmt(x) {
                    Ok(v) => stmt = Some(v),
                    Err(m) => errors.push(format!("{ctx}: «{x}»: {m}")),
                },
                _ => {}
            }
        }
        if e.conn.down {
            vsegs.insert((e.row, oc));
        }
        if e.conn.up && e.row > 0 {
            vsegs.insert((e.row - 1, oc));
        }
        if e.kind.is_block() {
            for k in 0..e.kind.output_pins().len() {
                drive.insert((e.row + k, oc));
            }
        } else if e.conn.right {
            drive.insert((e.row, oc));
        }
        elems.push(ElemPlan {
            kind: e.kind.clone(),
            row: e.row,
            col: e.col,
            out_col: oc,
            conn: e.conn,
            descriptor: e.descriptor.clone(),
            cond,
            stmt,
        });
    }
    elems.sort_by_key(|e| (e.out_col, e.row));
    RungPlan {
        pou: pi,
        rung: rung.index,
        elems,
        vsegs,
        drive,
        cols: rung.cols(),
    }
}
