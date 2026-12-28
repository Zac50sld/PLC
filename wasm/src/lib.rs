use wasm_bindgen::prelude::*;

use smbp::{html, parse_str, Simulator};

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

/// Parsea un proyecto XML `.smbp` dentro del navegador y devuelve su resumen.
#[wasm_bindgen]
pub fn project_summary(xml: &str) -> Result<String, JsValue> {
    let project = parse_str(xml).map_err(js_error)?;
    Ok(project.summary())
}

/// Renderiza el ladder como HTML autocontenido desde el navegador.
#[wasm_bindgen]
pub fn render_project(xml: &str, source: &str) -> Result<String, JsValue> {
    let project = parse_str(xml).map_err(js_error)?;
    Ok(html::render_project_html(&project, source))
}

/// Simulador persistente para manejar scans desde JavaScript.
#[wasm_bindgen]
pub struct BrowserSimulator {
    sim: Simulator,
}

#[wasm_bindgen]
impl BrowserSimulator {
    #[wasm_bindgen(constructor)]
    pub fn new(xml: &str) -> Result<BrowserSimulator, JsValue> {
        let project = parse_str(xml).map_err(js_error)?;
        Ok(Self {
            sim: Simulator::new(project),
        })
    }

    pub fn scan(&mut self) {
        self.sim.scan();
    }

    pub fn scan_n(&mut self, count: u32) {
        self.sim.scan_n(count as u64);
    }

    pub fn set(&mut self, operand: &str, value: i64) -> Result<(), JsValue> {
        self.sim.write(operand, value).map_err(js_error)
    }

    pub fn set_real(&mut self, operand: &str, value: f64) -> Result<(), JsValue> {
        self.sim.write_real(operand, value).map_err(js_error)
    }

    pub fn get(&self, operand: &str) -> Result<i64, JsValue> {
        use smbp::expr::Env;
        self.sim.read(operand).map_err(js_error)
    }

    pub fn get_real(&self, operand: &str) -> Result<f64, JsValue> {
        use smbp::expr::Env;
        self.sim.read_real(operand).map_err(js_error)
    }

    pub fn render_energy_html(&self, source: &str) -> String {
        html::render_project_html_with_sim(self.sim.project(), source, &self.sim)
    }

    pub fn time_ms(&self) -> u64 {
        self.sim.time_ms
    }
}
