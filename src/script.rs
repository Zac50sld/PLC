//! Guion de texto para manejar el simulador (sirve para probar un programa sin escribir Rust).
//!
//! ```text
//! # comentario
//! scanms 10          # milisegundos por scan
//! set %I0.0 1        # escribir un operando (0/1, número, true/false)
//! run 2s             # avanzar el reloj (ms, s o min)
//! scan 3             # avanzar N scans
//! print %Q0.0 %TM0.V # mostrar operandos
//! expect %Q0.0 = 1   # comprobar un valor
//! dump               # bits en 1 y palabras distintas de 0
//! ```

use std::io::Write;

use crate::expr::Env;
use crate::sim::Simulator;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub passed: usize,
    pub failed: usize,
}

/// Tiempo en milisegundos: `250ms`, `2s`, `1min`.
pub fn parse_time(s: &str) -> Result<u64, String> {
    let s = s.trim();
    let (num, mult) = if let Some(n) = s.strip_suffix("ms") {
        (n, 1.0)
    } else if let Some(n) = s.strip_suffix("min") {
        (n, 60_000.0)
    } else if let Some(n) = s.strip_suffix('s') {
        (n, 1_000.0)
    } else {
        return Err(format!("falta la unidad (ms, s o min): {s}"));
    };
    let v: f64 = num
        .trim()
        .parse()
        .map_err(|_| format!("tiempo inválido: {s}"))?;
    if v < 0.0 {
        return Err(format!("tiempo negativo: {s}"));
    }
    Ok((v * mult).round() as u64)
}

fn parse_value(s: &str) -> Result<i64, String> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "on" => Ok(1),
        "false" | "off" => Ok(0),
        o => o.parse().map_err(|_| format!("valor inválido: {s}")),
    }
}

/// Ejecuta el guion. Un error de sintaxis corta la ejecución; un `expect` que falla se cuenta.
pub fn run_script(sim: &mut Simulator, text: &str, out: &mut dyn Write) -> Result<Report, String> {
    let mut rep = Report::default();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |m: String| format!("línea {}: {m}", i + 1);
        let args: Vec<&str> = line.split_whitespace().collect();
        match args[0].to_ascii_lowercase().as_str() {
            "scanms" => {
                let n: u64 = args.get(1).and_then(|s| s.parse().ok()).filter(|n| *n > 0)
                    .ok_or_else(|| at("uso: scanms <ms>".into()))?;
                sim.scan_ms = n;
            }
            "set" => {
                if args.len() != 3 {
                    return Err(at("uso: set <operando> <valor>".into()));
                }
                if args[1].to_ascii_uppercase().starts_with("%MF") {
                    let v: f64 = args[2].parse().map_err(|_| at(format!("valor real inválido: {}", args[2])))?;
                    sim.write_real(args[1], v).map_err(&at)?;
                } else {
                    let v = parse_value(args[2]).map_err(&at)?;
                    sim.write(args[1], v).map_err(&at)?;
                }
            }
            "run" => {
                let ms = parse_time(args.get(1).copied().unwrap_or("")).map_err(&at)?;
                sim.run_ms(ms);
            }
            "scan" => {
                let n: u64 = match args.get(1) {
                    Some(s) => s.parse().map_err(|_| at(format!("cantidad inválida: {s}")))?,
                    None => 1,
                };
                sim.scan_n(n);
            }
            "print" => {
                for a in &args[1..] {
                    if a.to_ascii_uppercase().starts_with("%MF") {
                        match sim.read_real(a) {
                            Ok(v) => writeln!(out, "{a} = {v}").ok(),
                            Err(m) => writeln!(out, "{a}: {m}").ok(),
                        };
                    } else {
                        match sim.read(a) {
                            Ok(v) => writeln!(out, "{a} = {v}").ok(),
                            Err(m) => writeln!(out, "{a}: {m}").ok(),
                        };
                    }
                }
            }
            "expect" => {
                let rest = line[args[0].len()..].replace("==", "=");
                let (lhs, rhs) = rest
                    .split_once('=')
                    .ok_or_else(|| at("uso: expect <operando> = <valor>".into()))?;
                let (got, want, equal) = if lhs.trim().to_ascii_uppercase().starts_with("%MF") {
                    let want: f64 = rhs.trim().parse().map_err(|_| at(format!("valor real inválido: {}", rhs.trim())))?;
                    let got = sim.read_real(lhs.trim()).map_err(&at)?;
                    (got.to_string(), want.to_string(), (got - want).abs() <= f32::EPSILON as f64 * got.abs().max(want.abs()).max(1.0) * 2.0)
                } else {
                    let want = parse_value(rhs.trim()).map_err(&at)?;
                    let got = sim.read(lhs.trim()).map_err(&at)?;
                    (got.to_string(), want.to_string(), got == want)
                };
                if equal {
                    rep.passed += 1;
                } else {
                    rep.failed += 1;
                    writeln!(
                        out,
                        "FALLA (línea {}): {} = {got}, se esperaba {want} (t = {} ms)",
                        i + 1,
                        lhs.trim(),
                        sim.time_ms
                    )
                    .ok();
                }
            }
            "dump" => {
                for (k, v) in sim.mem.dump() {
                    writeln!(out, "{k} = {v}").ok();
                }
                for (k, v) in sim.mem.real_dump() {
                    writeln!(out, "{k} = {v}").ok();
                }
            }
            otro => return Err(at(format!("comando desconocido: {otro}"))),
        }
    }
    Ok(rep)
}
