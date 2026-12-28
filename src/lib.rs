//! Lector, visualizador y simulador de programas ladder `.smbp`
//! (Machine Expert Basic / SoMachine Basic, Schneider M221).
//!
//! Capas:
//! - [`parser`]: XML -> [`model::Project`]
//! - [`model`]: POU, rungs, elementos, conexiones y validación de la grilla
//! - [`render`]: un rung -> SVG
//! - [`html`]: proyecto completo -> página HTML autocontenida
//! - [`sim`]: simulador que ejecuta el ladder scan a scan
//!   (con [`memory`], [`expr`] y [`blocks`] como piezas)
//! - [`script`]: guion de texto para manejar el simulador
//! - [`edit`]: edición del ladder sobre el texto XML original
//! - [`web`]: servidor local para simular en el navegador (entradas, salidas y enlaces)

pub mod blocks;
pub mod edit;
pub mod expr;
pub mod html;
pub mod memory;
pub mod model;
pub mod parser;
pub mod render;
pub mod script;
pub mod sim;
#[cfg(not(target_arch = "wasm32"))]
pub mod web;

pub use model::*;
pub use parser::{parse_bytes, parse_file, parse_str, ParseError};
pub use sim::Simulator;
