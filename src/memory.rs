//! Operandos (`%I0.0`, `%MW1`, `%TM0.V`, `%MW10:X3`...) y memoria del simulador.

use std::collections::HashMap;

/// Tipo de bloque funcional cuyos campos se pueden leer (`%TM0.V`, `%C1.D`, `%DR0.S`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FbKind {
    Timer,
    Counter,
    Drum,
}

/// Operando ya clasificado. Las direcciones van normalizadas (mayúsculas, sin espacios).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// `%I0.0`, `%Q0.1`, `%M5`, `%S13`...
    Bit(String),
    /// `%MW0`, `%IW0.100`, `%QW0.100`, `%MD4`...
    Word(String),
    /// Bit de una palabra: `%MW2009:X0` -> (`%MW2009`, 0).
    WordBit(String, u32),
    /// Campo de un bloque: (tipo, dirección base, campo). Ej.: (Timer, `%TM0`, `V`).
    Field(FbKind, String, String),
}

pub fn normalize(s: &str) -> String {
    s.trim().to_ascii_uppercase()
}

/// Clasifica un operando. Devuelve `None` si no empieza con `%` o no se entiende.
pub fn parse_operand(text: &str) -> Option<Operand> {
    let s = normalize(text);
    let body = s.strip_prefix('%')?;
    if body.is_empty() {
        return None;
    }

    // Acceso a un bit de palabra: %MW10:X3
    if let Some((base, suffix)) = s.split_once(':') {
        let n = suffix.strip_prefix('X')?.parse::<u32>().ok()?;
        if n > 31 {
            return None;
        }
        return Some(Operand::WordBit(base.to_string(), n));
    }

    let letters: String = body
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    if letters.is_empty() {
        return None;
    }
    let rest = &body[letters.len()..];

    let fb = match letters.as_str() {
        "TM" => Some(FbKind::Timer),
        "C" => Some(FbKind::Counter),
        "DR" => Some(FbKind::Drum),
        _ => None,
    };
    if let Some(kind) = fb {
        let (num, field) = match rest.split_once('.') {
            Some((n, f)) => (n, f),
            None => (rest, ""),
        };
        if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        return Some(Operand::Field(
            kind,
            format!("%{letters}{num}"),
            field.to_string(),
        ));
    }

    let b = letters.as_bytes();
    let is_word = b.len() >= 2
        && matches!(b[0], b'I' | b'Q' | b'M' | b'K' | b'S')
        && matches!(b[1], b'W' | b'D' | b'F');
    if is_word {
        Some(Operand::Word(s))
    } else {
        Some(Operand::Bit(s))
    }
}

/// Ancho en bits de una palabra según su dirección (`%MW` = 16, `%MD`/`%MF` = 32).
fn word_width(addr: &str) -> u32 {
    match addr.as_bytes().get(2) {
        Some(b'D') | Some(b'F') => 32,
        _ => 16,
    }
}

/// Ajusta `v` al rango con signo de la palabra. Devuelve (valor, hubo_desborde).
pub fn wrap_word(addr: &str, v: i64) -> (i64, bool) {
    let (min, max, wrapped) = if word_width(addr) == 32 {
        (i32::MIN as i64, i32::MAX as i64, v as i32 as i64)
    } else {
        (i16::MIN as i64, i16::MAX as i64, v as i16 as i64)
    };
    if v >= min && v <= max {
        (v, false)
    } else {
        (wrapped, true)
    }
}

/// Memoria de bits y palabras. Lo que no se escribió vale 0.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    bits: HashMap<String, bool>,
    words: HashMap<String, i64>,
}

impl Memory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bit(&self, addr: &str) -> bool {
        self.bits.get(&normalize(addr)).copied().unwrap_or(false)
    }

    pub fn set_bit(&mut self, addr: &str, v: bool) {
        self.bits.insert(normalize(addr), v);
    }

    pub fn word(&self, addr: &str) -> i64 {
        self.words.get(&normalize(addr)).copied().unwrap_or(0)
    }

    /// Escribe la palabra tal cual; el ajuste de rango lo hace quien llama (`wrap_word`).
    pub fn set_word(&mut self, addr: &str, v: i64) {
        self.words.insert(normalize(addr), v);
    }

    pub fn word_bit(&self, addr: &str, n: u32) -> bool {
        (self.word(addr) >> n) & 1 == 1
    }

    pub fn set_word_bit(&mut self, addr: &str, n: u32, v: bool) {
        let mask = 1i64 << n;
        let w = self.word(addr);
        let nw = if v { w | mask } else { w & !mask };
        let (nw, _) = wrap_word(&normalize(addr), nw);
        self.set_word(addr, nw);
    }

    /// Bits en 1 y palabras distintas de 0, ordenados; sirve para volcar el estado.
    pub fn dump(&self) -> Vec<(String, i64)> {
        let mut v: Vec<(String, i64)> = Vec::new();
        for (k, b) in &self.bits {
            if *b {
                v.push((k.clone(), 1));
            }
        }
        for (k, w) in &self.words {
            if *w != 0 {
                v.push((k.clone(), *w));
            }
        }
        v.sort();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clasifica_operandos() {
        assert_eq!(parse_operand("%I0.0"), Some(Operand::Bit("%I0.0".into())));
        assert_eq!(parse_operand(" %m5 "), Some(Operand::Bit("%M5".into())));
        assert_eq!(parse_operand("%MW12"), Some(Operand::Word("%MW12".into())));
        assert_eq!(parse_operand("%QW0.100"), Some(Operand::Word("%QW0.100".into())));
        assert_eq!(
            parse_operand("%MW2009:X0"),
            Some(Operand::WordBit("%MW2009".into(), 0))
        );
        assert_eq!(
            parse_operand("%TM0.V"),
            Some(Operand::Field(FbKind::Timer, "%TM0".into(), "V".into()))
        );
        assert_eq!(
            parse_operand("%C1"),
            Some(Operand::Field(FbKind::Counter, "%C1".into(), "".into()))
        );
        assert_eq!(parse_operand("MW0"), None);
        assert_eq!(parse_operand("%"), None);
    }

    #[test]
    fn palabras_se_ajustan_a_16_y_32_bits() {
        assert_eq!(wrap_word("%MW0", 32767), (32767, false));
        assert_eq!(wrap_word("%MW0", 32768), (-32768, true));
        assert_eq!(wrap_word("%MD0", 32768), (32768, false));
    }

    #[test]
    fn bits_de_palabra() {
        let mut m = Memory::new();
        m.set_word_bit("%MW5", 3, true);
        assert_eq!(m.word("%MW5"), 8);
        assert!(m.word_bit("%MW5", 3));
        m.set_word_bit("%MW5", 3, false);
        assert_eq!(m.word("%MW5"), 0);
    }
}
