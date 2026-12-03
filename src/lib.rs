//! Lector y visualizador de programas ladder `.smbp`
//! (Machine Expert Basic / SoMachine Basic, Schneider M221).
//!
//! Capas:
//! - [`parser`]: XML -> [`model::Project`]
//! - [`model`]: POU, rungs, elementos, conexiones y validación de la grilla
//! - [`render`]: un rung -> SVG
//! - [`html`]: proyecto completo -> página HTML autocontenida

pub mod html;
pub mod model;
pub mod parser;
pub mod render;

pub use model::*;
pub use parser::{parse_bytes, parse_file, parse_str, ParseError};
