//! Modelo de datos de un proyecto `.smbp`.
//!
//! ## Cómo se interpreta la grilla
//!
//! Cada rung es una grilla de filas x 11 columnas (columna 0 = riel izquierdo,
//! columna 10 = columna de salidas/bobinas). Cada elemento ocupa una celda
//! ancla `(row, column)` y puede ocupar más (ver [`ElementKind::width`] y
//! [`ElementKind::height`]).
//!
//! Los flags de `ChosenConnection` se leen así:
//! - `Left`: el elemento se conecta con lo que sale de la columna anterior
//!   (o con el riel izquierdo si está en la columna 0).
//! - `Right`: la salida del elemento sigue hacia la columna siguiente.
//! - `Up` / `Down`: el nodo de **salida** del elemento (su borde derecho) se
//!   une con el nodo de salida del elemento de la fila de arriba / abajo,
//!   en la misma columna de salida. Así se arman las ramas en paralelo (OR).

use std::collections::{BTreeMap, HashMap};

/// Cantidad mínima de columnas de un rung en Machine Expert Basic (0..=10).
pub const MIN_COLS: usize = 11;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Connections {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

impl Connections {
    /// Parsea textos como `"Down, Left, Right"`.
    pub fn parse(s: &str) -> Self {
        let mut c = Connections::default();
        for part in s.split(',') {
            match part.trim() {
                "Left" => c.left = true,
                "Right" => c.right = true,
                "Up" => c.up = true,
                "Down" => c.down = true,
                _ => {}
            }
        }
        c
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElementKind {
    Line,
    VerticalLine,
    NormalContact,
    NegatedContact,
    RisingEdge,
    FallingEdge,
    Coil,
    NegatedCoil,
    SetCoil,
    ResetCoil,
    Timer,
    Counter,
    Drum,
    Comparison,
    Operation,
    /// Tipo que todavía no conocemos; se conserva el nombre original del XML.
    Other(String),
}

impl ElementKind {
    pub fn from_xml(name: &str) -> Self {
        match name {
            "Line" => Self::Line,
            "VerticalLine" => Self::VerticalLine,
            "NormalContact" => Self::NormalContact,
            "NegatedContact" => Self::NegatedContact,
            "RisingEdge" => Self::RisingEdge,
            "FallingEdge" => Self::FallingEdge,
            "Coil" => Self::Coil,
            "NegatedCoil" => Self::NegatedCoil,
            "SetCoil" => Self::SetCoil,
            "ResetCoil" => Self::ResetCoil,
            "Timer" => Self::Timer,
            "Counter" => Self::Counter,
            "Drum" => Self::Drum,
            "Comparison" => Self::Comparison,
            "Operation" => Self::Operation,
            other => Self::Other(other.to_string()),
        }
    }

    pub fn xml_name(&self) -> &str {
        match self {
            Self::Line => "Line",
            Self::VerticalLine => "VerticalLine",
            Self::NormalContact => "NormalContact",
            Self::NegatedContact => "NegatedContact",
            Self::RisingEdge => "RisingEdge",
            Self::FallingEdge => "FallingEdge",
            Self::Coil => "Coil",
            Self::NegatedCoil => "NegatedCoil",
            Self::SetCoil => "SetCoil",
            Self::ResetCoil => "ResetCoil",
            Self::Timer => "Timer",
            Self::Counter => "Counter",
            Self::Drum => "Drum",
            Self::Comparison => "Comparison",
            Self::Operation => "Operation",
            Self::Other(s) => s,
        }
    }

    /// Columnas que ocupa. Medido sobre los proyectos de ejemplo: los bloques
    /// (temporizador, contador, tambor) y las cajas de comparación/operación
    /// ocupan 2 columnas; el resto, 1.
    pub fn width(&self) -> usize {
        match self {
            Self::Timer | Self::Counter | Self::Drum | Self::Comparison | Self::Operation => 2,
            _ => 1,
        }
    }

    /// Filas que ocupa (una por pin de entrada).
    pub fn height(&self) -> usize {
        match self {
            Self::Timer => 2,
            Self::Counter => 4,
            Self::Drum => 2,
            _ => 1,
        }
    }

    pub fn is_block(&self) -> bool {
        matches!(self, Self::Timer | Self::Counter | Self::Drum)
    }

    pub fn is_contact(&self) -> bool {
        matches!(
            self,
            Self::NormalContact | Self::NegatedContact | Self::RisingEdge | Self::FallingEdge
        )
    }

    pub fn is_coil(&self) -> bool {
        matches!(
            self,
            Self::Coil | Self::NegatedCoil | Self::SetCoil | Self::ResetCoil
        )
    }

    /// Pines de entrada de un bloque; el pin `k` está en la fila `row + k`.
    pub fn input_pins(&self) -> &'static [&'static str] {
        match self {
            Self::Timer => &["IN"],
            Self::Counter => &["R", "S", "CU", "CD"],
            Self::Drum => &["R", "U"],
            _ => &[],
        }
    }

    /// Pines de salida de un bloque; el pin `k` está en la fila `row + k`.
    pub fn output_pins(&self) -> &'static [&'static str] {
        match self {
            Self::Timer => &["Q"],
            Self::Counter => &["E", "D", "F"],
            Self::Drum => &["F"],
            _ => &[],
        }
    }
}

#[derive(Debug, Clone)]
pub struct Element {
    pub kind: ElementKind,
    pub row: usize,
    pub col: usize,
    pub conn: Connections,
    /// Operando, por ejemplo `%I0.0`, `%TM0`, `%C1`.
    pub descriptor: Option<String>,
    pub symbol: Option<String>,
    pub comment: Option<String>,
    /// Texto de `ComparisonExpression` u `OperationExpression`.
    pub expression: Option<String>,
}

impl Element {
    /// Última columna que ocupa; ahí está su nodo de salida.
    pub fn out_col(&self) -> usize {
        self.col + self.kind.width() - 1
    }

    /// Texto corto para mostrar: operando, expresión o nombre del tipo.
    pub fn display_text(&self) -> String {
        self.descriptor
            .clone()
            .or_else(|| self.expression.clone())
            .unwrap_or_else(|| self.kind.xml_name().to_string())
    }
}

#[derive(Debug, Clone)]
pub struct IlLine {
    pub text: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Rung {
    /// Posición dentro del POU (desde 0).
    pub index: usize,
    pub name: String,
    pub comment: Option<String>,
    pub label: Option<String>,
    pub elements: Vec<Element>,
    /// Lista de instrucciones (IL) que acompaña al ladder.
    pub il: Vec<IlLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
    Overlap,
    DanglingRight,
    DanglingLeft,
    DanglingUp,
    DanglingDown,
}

#[derive(Debug, Clone)]
pub struct Issue {
    pub kind: IssueKind,
    pub row: usize,
    pub col: usize,
    pub message: String,
}

impl Rung {
    pub fn rows(&self) -> usize {
        self.elements
            .iter()
            .map(|e| e.row + e.kind.height())
            .max()
            .unwrap_or(1)
    }

    pub fn cols(&self) -> usize {
        self.elements
            .iter()
            .map(|e| e.out_col() + 1)
            .max()
            .unwrap_or(0)
            .max(MIN_COLS)
    }

    /// Celda -> índice del elemento que la cubre (considerando su tamaño).
    pub fn occupancy(&self) -> HashMap<(usize, usize), usize> {
        let mut occ = HashMap::new();
        for (i, e) in self.elements.iter().enumerate() {
            for dr in 0..e.kind.height() {
                for dc in 0..e.kind.width() {
                    occ.entry((e.row + dr, e.col + dc)).or_insert(i);
                }
            }
        }
        occ
    }

    /// Revisa que la grilla sea coherente: sin superposiciones y con cada
    /// conexión declarada apuntando a algo que la reciba.
    pub fn issues(&self) -> Vec<Issue> {
        let mut issues = Vec::new();
        let mut occ: HashMap<(usize, usize), usize> = HashMap::new();
        for (i, e) in self.elements.iter().enumerate() {
            for dr in 0..e.kind.height() {
                for dc in 0..e.kind.width() {
                    let cell = (e.row + dr, e.col + dc);
                    if let Some(&j) = occ.get(&cell) {
                        issues.push(Issue {
                            kind: IssueKind::Overlap,
                            row: cell.0,
                            col: cell.1,
                            message: format!(
                                "la celda ({}, {}) la ocupan {} y {}",
                                cell.0,
                                cell.1,
                                self.elements[j].display_text(),
                                e.display_text()
                            ),
                        });
                    } else {
                        occ.insert(cell, i);
                    }
                }
            }
        }

        let cols = self.cols();
        let by_out: HashMap<(usize, usize), usize> = self
            .elements
            .iter()
            .enumerate()
            .map(|(i, e)| ((e.row, e.out_col()), i))
            .collect();

        for e in &self.elements {
            let oc = e.out_col();
            let name = format!("{} (fila {}, columna {})", e.display_text(), e.row, e.col);

            // Un destino/origen válido es un elemento anclado en la columna
            // contigua que acepte la conexión, o un pin de bloque (fila distinta
            // del ancla del bloque).
            let target_ok = |row: usize| -> bool {
                match occ.get(&(row, oc + 1)) {
                    Some(&j) => {
                        let t = &self.elements[j];
                        t.col == oc + 1 && (t.row != row || t.conn.left)
                    }
                    None => false,
                }
            };
            let source_ok = |row: usize| -> bool {
                e.col > 0
                    && match occ.get(&(row, e.col - 1)) {
                        Some(&j) => {
                            let s = &self.elements[j];
                            // Un bloque (temporizador, contador, tambor) alimenta por sus pines de
                            // salida aunque no traiga `Right` (pasa en rungs MULTIFB).
                            s.out_col() == e.col - 1
                                && (s.row != row || s.conn.right || s.kind.is_block())
                        }
                        None => false,
                    }
            };

            // En un bloque, `Right`/`Left` significan "algún pin de salida/entrada
            // está conectado", no necesariamente el de la primera fila.
            if e.conn.right && oc + 1 < cols {
                let ok = if e.kind.is_block() {
                    (0..e.kind.output_pins().len()).any(|k| target_ok(e.row + k))
                } else {
                    target_ok(e.row)
                };
                if !ok {
                    issues.push(Issue {
                        kind: IssueKind::DanglingRight,
                        row: e.row,
                        col: e.col,
                        message: format!("{name}: sale hacia la derecha pero nada lo recibe"),
                    });
                }
            }

            if e.conn.left && e.col > 0 {
                let ok = if e.kind.is_block() {
                    (0..e.kind.input_pins().len()).any(|k| source_ok(e.row + k))
                } else {
                    source_ok(e.row)
                };
                if !ok {
                    issues.push(Issue {
                        kind: IssueKind::DanglingLeft,
                        row: e.row,
                        col: e.col,
                        message: format!("{name}: espera entrada por la izquierda pero nada llega"),
                    });
                }
            }

            if e.conn.down {
                let ok = by_out
                    .get(&(e.row + 1, oc))
                    .map(|&j| self.elements[j].conn.up)
                    .unwrap_or(false);
                if !ok {
                    issues.push(Issue {
                        kind: IssueKind::DanglingDown,
                        row: e.row,
                        col: e.col,
                        message: format!("{name}: baja pero la fila de abajo no lo recibe"),
                    });
                }
            }

            if e.conn.up {
                let ok = e.row > 0
                    && by_out
                        .get(&(e.row - 1, oc))
                        .map(|&j| self.elements[j].conn.down)
                        .unwrap_or(false);
                if !ok {
                    issues.push(Issue {
                        kind: IssueKind::DanglingUp,
                        row: e.row,
                        col: e.col,
                        message: format!("{name}: sube pero la fila de arriba no lo recibe"),
                    });
                }
            }
        }
        issues
    }
}

#[derive(Debug, Clone)]
pub struct Pou {
    pub name: String,
    pub section: i32,
    pub rungs: Vec<Rung>,
}

/// Configuración de un temporizador `%TMn` (sección `Timers`).
#[derive(Debug, Clone)]
pub struct TimerCfg {
    pub address: String,
    pub symbol: Option<String>,
    pub comment: Option<String>,
    /// `TON` si el XML no dice otra cosa; también `TOF` o `TP`.
    pub kind: String,
    pub preset: Option<u32>,
    pub base: Option<String>,
}

/// Configuración de un contador `%Cn` (sección `Counters`).
#[derive(Debug, Clone)]
pub struct CounterCfg {
    pub address: String,
    pub symbol: Option<String>,
    pub comment: Option<String>,
    pub preset: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Off,
    On,
    Unavailable,
}

#[derive(Debug, Clone)]
pub struct DrumBit {
    pub index: usize,
    pub output: Option<String>,
    pub steps: Vec<StepState>,
}

/// Configuración de un tambor `%DRn` (sección `Drums`).
#[derive(Debug, Clone)]
pub struct DrumCfg {
    pub address: String,
    pub symbol: Option<String>,
    pub comment: Option<String>,
    pub steps_number: Option<usize>,
    pub bits: Vec<DrumBit>,
}

#[derive(Debug, Clone, Default)]
pub struct Project {
    pub name: String,
    pub full_name: Option<String>,
    pub version: Option<String>,
    pub pous: Vec<Pou>,
    pub timers: Vec<TimerCfg>,
    pub counters: Vec<CounterCfg>,
    pub drums: Vec<DrumCfg>,
}

impl Project {
    pub fn timer(&self, address: &str) -> Option<&TimerCfg> {
        self.timers.iter().find(|t| t.address == address)
    }

    pub fn counter(&self, address: &str) -> Option<&CounterCfg> {
        self.counters.iter().find(|c| c.address == address)
    }

    pub fn drum(&self, address: &str) -> Option<&DrumCfg> {
        self.drums.iter().find(|d| d.address == address)
    }

    pub fn rung_count(&self) -> usize {
        self.pous.iter().map(|p| p.rungs.len()).sum()
    }

    /// Cantidad de elementos por tipo (nombre XML), ordenado alfabéticamente.
    pub fn element_counts(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for p in &self.pous {
            for r in &p.rungs {
                for e in &r.elements {
                    *m.entry(e.kind.xml_name().to_string()).or_insert(0) += 1;
                }
            }
        }
        m
    }

    /// Todos los problemas de grilla: (POU, rung, problema).
    pub fn all_issues(&self) -> Vec<(String, usize, Issue)> {
        let mut out = Vec::new();
        for p in &self.pous {
            for r in &p.rungs {
                for i in r.issues() {
                    out.push((p.name.clone(), r.index, i));
                }
            }
        }
        out
    }

    /// Resumen de texto para la consola.
    pub fn summary(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("Proyecto: {}\n", self.name));
        if let Some(v) = &self.version {
            s.push_str(&format!("Versión del formato: {v}\n"));
        }
        s.push_str(&format!(
            "POU: {} · rungs: {} · temporizadores: {} · contadores: {} · tambores: {}\n",
            self.pous.len(),
            self.rung_count(),
            self.timers.len(),
            self.counters.len(),
            self.drums.len()
        ));
        for p in &self.pous {
            s.push_str(&format!(
                "  [{}] {} ({} rungs)\n",
                p.section,
                p.name,
                p.rungs.len()
            ));
            for r in &p.rungs {
                let title = if r.name.is_empty() { "(sin nombre)" } else { &r.name };
                s.push_str(&format!(
                    "      rung {}: {} · {} elementos · {}x{}\n",
                    r.index,
                    title,
                    r.elements.len(),
                    r.rows(),
                    r.cols()
                ));
            }
        }
        s.push_str("Elementos por tipo:\n");
        for (k, v) in self.element_counts() {
            s.push_str(&format!("  {k}: {v}\n"));
        }
        s
    }
}

/// Texto legible de la base de tiempo del XML (`OneSecond` -> `1 s`).
pub fn base_label(base: &str) -> String {
    if base.contains("Hundred") {
        "100 ms".into()
    } else if base.contains("TenMilli") {
        "10 ms".into()
    } else if base.contains("OneMilli") {
        "1 ms".into()
    } else if base.contains("Second") {
        "1 s".into()
    } else if base.contains("Minute") {
        "1 min".into()
    } else {
        base.to_string()
    }
}
