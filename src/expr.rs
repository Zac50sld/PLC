//! Expresiones de los bloques `Comparison` y `Operation`:
//! `%MW1 >= 500`, `%C0.V = 9999`, `%MW0 := %MW1 * 2 + 10`, `INC %MW3`.
//!
//! Las operaciones enteras usan 64 bits; los reales (`%MF`) usan `f64` durante
//! la expresión y se guardan como IEEE-754 de 32 bits.

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(i64),
    Float(f64),
    Operand(String),
    Ident(String),
    LParen,
    RParen,
    Comma,
    Plus,
    Minus,
    Star,
    Slash,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Assign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Or,
    Xor,
    And,
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(i64),
    Float(f64),
    Operand(String),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `%MW0 := expresión`
    Assign(String, Expr),
    Inc(String),
    Dec(String),
}

/// Quien sabe leer el valor de un operando (lo implementa el simulador).
pub trait Env {
    fn read(&self, operand: &str) -> Result<i64, String>;
    fn read_real(&self, operand: &str) -> Result<f64, String> {
        self.read(operand).map(|v| v as f64)
    }
}

// --- tokenizador ------------------------------------------------------------

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut out = Vec::new();

    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }

        if c == '%' {
            let start = i;
            i += 1;
            while i < n {
                let ch = chars[i];
                let colon_x = ch == ':' && i + 1 < n && (chars[i + 1] == 'X' || chars[i + 1] == 'x');
                if ch.is_ascii_alphanumeric() || ch == '.' || ch == '_' || colon_x {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push(Tok::Operand(chars[start..i].iter().collect()));
            continue;
        }

        if c.is_ascii_digit() {
            let start = i;
            while i < n && chars[i].is_ascii_digit() {
                i += 1;
            }
            // 16#FF, 2#1010
            if i < n && chars[i] == '#' {
                let base_txt: String = chars[start..i].iter().collect();
                let base: u32 = base_txt
                    .parse()
                    .map_err(|_| format!("base numérica inválida: {base_txt}"))?;
                if !(2..=16).contains(&base) {
                    return Err(format!("base numérica fuera de rango: {base}"));
                }
                i += 1;
                let ds = i;
                while i < n && chars[i].is_ascii_alphanumeric() {
                    i += 1;
                }
                let digits: String = chars[ds..i].iter().collect();
                let v = i64::from_str_radix(&digits, base)
                    .map_err(|_| format!("número inválido: {base}#{digits}"))?;
                out.push(Tok::Num(v));
                continue;
            }
            // Reales decimales y notación exponencial, por ejemplo 1.5 o 1E-3.
            let mut is_float = false;
            if i + 1 < n && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < n && chars[i].is_ascii_digit() {
                    i += 1;
                }
                is_float = true;
            }
            if i < n && matches!(chars[i], 'e' | 'E') {
                let exponent = i;
                i += 1;
                if i < n && matches!(chars[i], '+' | '-') {
                    i += 1;
                }
                let digits = i;
                while i < n && chars[i].is_ascii_digit() {
                    i += 1;
                }
                if digits == i {
                    let txt: String = chars[start..i].iter().collect();
                    return Err(format!("exponente inválido: {txt} (posición {})", exponent + 1));
                }
                is_float = true;
            }
            if is_float {
                let txt: String = chars[start..i].iter().collect();
                let f: f64 = txt.parse().map_err(|_| format!("número inválido: {txt}"))?;
                out.push(Tok::Float(f));
                continue;
            }
            let txt: String = chars[start..i].iter().collect();
            let v: i64 = txt.parse().map_err(|_| format!("número inválido: {txt}"))?;
            out.push(Tok::Num(v));
            continue;
        }

        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < n && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push(Tok::Ident(word.to_ascii_uppercase()));
            continue;
        }

        let next = if i + 1 < n { Some(chars[i + 1]) } else { None };
        match c {
            '(' => out.push(Tok::LParen),
            ')' => out.push(Tok::RParen),
            ',' => out.push(Tok::Comma),
            '+' => out.push(Tok::Plus),
            '-' => out.push(Tok::Minus),
            '*' => out.push(Tok::Star),
            '/' => out.push(Tok::Slash),
            '=' => out.push(Tok::Eq),
            '<' => {
                if next == Some('>') {
                    out.push(Tok::Ne);
                    i += 1;
                } else if next == Some('=') {
                    out.push(Tok::Le);
                    i += 1;
                } else {
                    out.push(Tok::Lt);
                }
            }
            '>' => {
                if next == Some('=') {
                    out.push(Tok::Ge);
                    i += 1;
                } else {
                    out.push(Tok::Gt);
                }
            }
            ':' => {
                if next == Some('=') {
                    out.push(Tok::Assign);
                    i += 1;
                } else {
                    return Err("':' inesperado".to_string());
                }
            }
            other => return Err(format!("carácter inesperado: '{other}'")),
        }
        i += 1;
    }
    Ok(out)
}

// --- parser -----------------------------------------------------------------

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn bump(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn is_ident(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(s)) if s == kw)
    }

    fn or(&mut self) -> Result<Expr, String> {
        let mut l = self.xor()?;
        while self.is_ident("OR") {
            self.pos += 1;
            let r = self.xor()?;
            l = Expr::Bin(BinOp::Or, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn xor(&mut self) -> Result<Expr, String> {
        let mut l = self.and()?;
        while self.is_ident("XOR") {
            self.pos += 1;
            let r = self.and()?;
            l = Expr::Bin(BinOp::Xor, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn and(&mut self) -> Result<Expr, String> {
        let mut l = self.cmp()?;
        while self.is_ident("AND") {
            self.pos += 1;
            let r = self.cmp()?;
            l = Expr::Bin(BinOp::And, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn cmp(&mut self) -> Result<Expr, String> {
        let mut l = self.add()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Eq) => BinOp::Eq,
                Some(Tok::Ne) => BinOp::Ne,
                Some(Tok::Lt) => BinOp::Lt,
                Some(Tok::Gt) => BinOp::Gt,
                Some(Tok::Le) => BinOp::Le,
                Some(Tok::Ge) => BinOp::Ge,
                _ => break,
            };
            self.pos += 1;
            let r = self.add()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn add(&mut self) -> Result<Expr, String> {
        let mut l = self.mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => BinOp::Add,
                Some(Tok::Minus) => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let r = self.mul()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn mul(&mut self) -> Result<Expr, String> {
        let mut l = self.unary()?;
        loop {
            let op = if self.peek() == Some(&Tok::Star) {
                BinOp::Mul
            } else if self.peek() == Some(&Tok::Slash) {
                BinOp::Div
            } else if self.is_ident("MOD") {
                BinOp::Mod
            } else {
                break;
            };
            self.pos += 1;
            let r = self.unary()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat(&Tok::Minus) {
            let e = self.unary()?;
            return Ok(Expr::Neg(Box::new(e)));
        }
        if self.is_ident("NOT") {
            self.pos += 1;
            let e = self.unary()?;
            return Ok(Expr::Not(Box::new(e)));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.bump() {
            Some(Tok::Num(n)) => Ok(Expr::Num(n)),
            Some(Tok::Float(n)) => Ok(Expr::Float(n)),
            Some(Tok::Operand(s)) => Ok(Expr::Operand(s)),
            Some(Tok::LParen) => {
                let e = self.or()?;
                if !self.eat(&Tok::RParen) {
                    return Err("falta ')'".to_string());
                }
                Ok(e)
            }
            Some(Tok::Ident(name)) => {
                if self.eat(&Tok::LParen) {
                    let mut args = Vec::new();
                    if !self.eat(&Tok::RParen) {
                        loop {
                            args.push(self.or()?);
                            if self.eat(&Tok::Comma) {
                                continue;
                            }
                            if self.eat(&Tok::RParen) {
                                break;
                            }
                            return Err(format!("falta ')' en la llamada a {name}"));
                        }
                    }
                    Ok(Expr::Call(name, args))
                } else {
                    match name.as_str() {
                        "TRUE" => Ok(Expr::Num(1)),
                        "FALSE" => Ok(Expr::Num(0)),
                        other => Err(format!("palabra inesperada: {other}")),
                    }
                }
            }
            Some(other) => Err(format!("símbolo inesperado: {other:?}")),
            None => Err("la expresión está incompleta".to_string()),
        }
    }
}

fn clean(s: &str) -> &str {
    s.trim().trim_start_matches('[').trim_end_matches(']').trim()
}

/// Parsea una condición o una expresión aritmética (`%MW1 >= 500`, `%MW1 + 3`).
pub fn parse_expr(s: &str) -> Result<Expr, String> {
    let toks = tokenize(clean(s))?;
    if toks.is_empty() {
        return Err("expresión vacía".to_string());
    }
    let mut p = Parser { toks, pos: 0 };
    let e = p.or()?;
    if p.pos < p.toks.len() {
        return Err(format!("sobra texto: {:?}", p.toks[p.pos]));
    }
    Ok(e)
}

/// Parsea una instrucción de `Operation`: `%MW0 := expr`, `INC %MW0`, `DEC %MW0`.
pub fn parse_stmt(s: &str) -> Result<Stmt, String> {
    let toks = tokenize(clean(s))?;
    match toks.as_slice() {
        [Tok::Ident(k), Tok::Operand(o)] if k == "INC" => Ok(Stmt::Inc(o.clone())),
        [Tok::Ident(k), Tok::Operand(o)] if k == "DEC" => Ok(Stmt::Dec(o.clone())),
        [Tok::Operand(dest), Tok::Assign, rest @ ..] => {
            if rest.is_empty() {
                return Err("falta la expresión después de ':='".to_string());
            }
            let mut p = Parser {
                toks: rest.to_vec(),
                pos: 0,
            };
            let e = p.or()?;
            if p.pos < p.toks.len() {
                return Err(format!("sobra texto: {:?}", p.toks[p.pos]));
            }
            Ok(Stmt::Assign(dest.clone(), e))
        }
        _ => Err("instrucción no reconocida".to_string()),
    }
}

// --- evaluación -------------------------------------------------------------

/// `true` si la expresión da un resultado lógico (comparaciones, bits y combinaciones).
fn is_bool(e: &Expr) -> bool {
    match e {
        Expr::Bin(op, a, b) => match op {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => true,
            BinOp::And | BinOp::Or | BinOp::Xor => is_bool(a) && is_bool(b),
            _ => false,
        },
        Expr::Not(x) => is_bool(x),
        Expr::Operand(s) => match crate::memory::parse_operand(s) {
            Some(crate::memory::Operand::Bit(_)) | Some(crate::memory::Operand::WordBit(_, _)) => {
                true
            }
            Some(crate::memory::Operand::Field(_, _, f)) => {
                matches!(f.as_str(), "Q" | "E" | "D" | "F")
            }
            _ => false,
        },
        _ => false,
    }
}

fn arg<'a>(name: &str, args: &'a [Expr], n: usize) -> Result<&'a Expr, String> {
    args.get(n)
        .ok_or_else(|| format!("{name}: faltan argumentos"))
}

fn eval_shift(name: &str, x: i64, n: i64) -> Result<i64, String> {
    if !(0..=63).contains(&n) {
        return Err(format!("{name}: cantidad de bits fuera de rango ({n})"));
    }
    let n = n as u32;
    Ok(match name {
        "SHL" => x.wrapping_shl(n),
        "SHR" => x.wrapping_shr(n),
        "ROL" => (x as u16).rotate_left(n % 16) as i16 as i64,
        _ => (x as u16).rotate_right(n % 16) as i16 as i64,
    })
}

fn call(name: &str, args: &[Expr], env: &dyn Env) -> Result<i64, String> {
    match name {
        "ABS" => Ok(eval(arg(name, args, 0)?, env)?.wrapping_abs()),
        "SQRT" => {
            let x = eval(arg(name, args, 0)?, env)?;
            if x < 0 {
                Err("SQRT de un número negativo".to_string())
            } else {
                Ok((x as f64).sqrt() as i64)
            }
        }
        "SHL" | "SHR" | "ROL" | "ROR" => {
            let x = eval(arg(name, args, 0)?, env)?;
            let n = eval(arg(name, args, 1)?, env)?;
            eval_shift(name, x, n)
        }
        other => Err(format!("función no soportada: {other}")),
    }
}

pub fn eval(e: &Expr, env: &dyn Env) -> Result<i64, String> {
    if has_real(e) {
        let v = eval_real(e, env)?;
        if !v.is_finite() || v < i64::MIN as f64 || v > i64::MAX as f64 {
            return Err("resultado real fuera del rango entero".to_string());
        }
        return Ok(v as i64);
    }
    Ok(match e {
        Expr::Num(n) => *n,
        Expr::Float(n) => *n as i64,
        Expr::Operand(s) => env.read(s)?,
        Expr::Neg(x) => eval(x, env)?.wrapping_neg(),
        Expr::Not(x) => {
            let v = eval(x, env)?;
            if is_bool(x) {
                (v == 0) as i64
            } else {
                !v
            }
        }
        Expr::Bin(op, a, b) => {
            let x = eval(a, env)?;
            let y = eval(b, env)?;
            match op {
                BinOp::Or => x | y,
                BinOp::Xor => x ^ y,
                BinOp::And => x & y,
                BinOp::Eq => (x == y) as i64,
                BinOp::Ne => (x != y) as i64,
                BinOp::Lt => (x < y) as i64,
                BinOp::Gt => (x > y) as i64,
                BinOp::Le => (x <= y) as i64,
                BinOp::Ge => (x >= y) as i64,
                BinOp::Add => x.wrapping_add(y),
                BinOp::Sub => x.wrapping_sub(y),
                BinOp::Mul => x.wrapping_mul(y),
                BinOp::Div => {
                    if y == 0 {
                        return Err("división por cero".to_string());
                    }
                    x.wrapping_div(y)
                }
                BinOp::Mod => {
                    if y == 0 {
                        return Err("módulo por cero".to_string());
                    }
                    x.wrapping_rem(y)
                }
            }
        }
        Expr::Call(name, args) => call(name, args, env)?,
    })
}

pub fn has_real(e: &Expr) -> bool {
    match e {
        Expr::Float(_) => true,
        Expr::Operand(s) => matches!(crate::memory::parse_operand(s), Some(crate::memory::Operand::Real(_))),
        Expr::Neg(x) | Expr::Not(x) => has_real(x),
        Expr::Bin(_, a, b) => has_real(a) || has_real(b),
        Expr::Call(_, args) => args.iter().any(has_real),
        Expr::Num(_) => false,
    }
}

pub fn eval_real(e: &Expr, env: &dyn Env) -> Result<f64, String> {
    Ok(match e {
        Expr::Num(n) => *n as f64,
        Expr::Float(n) => *n,
        Expr::Operand(s) => env.read_real(s)?,
        Expr::Neg(x) => -eval_real(x, env)?,
        Expr::Not(x) => {
            let v = eval_real(x, env)?;
            if is_bool(x) { (v == 0.0) as u8 as f64 } else { (!(v as i64)) as f64 }
        }
        Expr::Bin(op, a, b) => {
            let x = eval_real(a, env)?;
            let y = eval_real(b, env)?;
            match op {
                BinOp::Or => ((x as i64) | (y as i64)) as f64,
                BinOp::Xor => ((x as i64) ^ (y as i64)) as f64,
                BinOp::And => ((x as i64) & (y as i64)) as f64,
                BinOp::Eq => (x == y) as u8 as f64,
                BinOp::Ne => (x != y) as u8 as f64,
                BinOp::Lt => (x < y) as u8 as f64,
                BinOp::Gt => (x > y) as u8 as f64,
                BinOp::Le => (x <= y) as u8 as f64,
                BinOp::Ge => (x >= y) as u8 as f64,
                BinOp::Add => x + y,
                BinOp::Sub => x - y,
                BinOp::Mul => x * y,
                BinOp::Div if y == 0.0 => return Err("división por cero".to_string()),
                BinOp::Div => x / y,
                BinOp::Mod if y == 0.0 => return Err("módulo por cero".to_string()),
                BinOp::Mod => x % y,
            }
        }
        Expr::Call(name, args) => match name.as_str() {
            "ABS" => eval_real(arg(name, args, 0)?, env)?.abs(),
            "SQRT" => {
                let x = eval_real(arg(name, args, 0)?, env)?;
                if x >= 0.0 {
                    x.sqrt()
                } else {
                    return Err("SQRT de un número negativo".to_string());
                }
            }
            "SHL" | "SHR" | "ROL" | "ROR" => {
                let x = eval_real(arg(name, args, 0)?, env)? as i64;
                let n = eval_real(arg(name, args, 1)?, env)? as i64;
                eval_shift(name, x, n)? as f64
            }
            other => return Err(format!("función no soportada: {other}")),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct Vars(HashMap<String, i64>);

    impl Env for Vars {
        fn read(&self, operand: &str) -> Result<i64, String> {
            Ok(self.0.get(&operand.to_ascii_uppercase()).copied().unwrap_or(0))
        }
    }

    fn vars(pairs: &[(&str, i64)]) -> Vars {
        Vars(pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect())
    }

    fn calc(s: &str, v: &Vars) -> i64 {
        eval(&parse_expr(s).unwrap(), v).unwrap()
    }

    #[test]
    fn comparaciones_del_proyecto() {
        let v = vars(&[("%MW1", 500), ("%C0.V", 9999)]);
        assert_eq!(calc("%MW1 >= 500", &v), 1);
        assert_eq!(calc("%MW1 > 500", &v), 0);
        assert_eq!(calc("%MW1 <> 3", &v), 1);
        assert_eq!(calc("%C0.V = 9999", &v), 1);
        assert_eq!(calc("%MW1 <= 600", &v), 1);
    }

    #[test]
    fn aritmetica_y_precedencia() {
        let v = vars(&[("%MW1", 7)]);
        assert_eq!(calc("%MW1 * 2 + 10", &v), 24);
        assert_eq!(calc("2 + 3 * 4", &v), 14);
        assert_eq!(calc("(2 + 3) * 4", &v), 20);
        assert_eq!(calc("17 MOD 5", &v), 2);
        assert_eq!(calc("-%MW1 + 1", &v), -6);
        assert_eq!(calc("16#FF", &v), 255);
        assert_eq!(calc("2#101", &v), 5);
    }

    #[test]
    fn logica() {
        let v = vars(&[("%MW1", 5)]);
        assert_eq!(calc("%MW1 > 1 AND %MW1 < 10", &v), 1);
        assert_eq!(calc("%MW1 > 7 OR %MW1 = 5", &v), 1);
        assert_eq!(calc("NOT (%MW1 = 5)", &v), 0);
        assert_eq!(calc("SHL(1, 4)", &v), 16);
        assert_eq!(calc("ABS(-3)", &v), 3);
    }

    #[test]
    fn instrucciones() {
        assert_eq!(
            parse_stmt("%MW0 := 5000").unwrap(),
            Stmt::Assign("%MW0".into(), Expr::Num(5000))
        );
        assert_eq!(
            parse_stmt("%QW0.100 := %MW0").unwrap(),
            Stmt::Assign("%QW0.100".into(), Expr::Operand("%MW0".into()))
        );
        assert_eq!(parse_stmt("INC %MW3").unwrap(), Stmt::Inc("%MW3".into()));
        assert_eq!(parse_stmt("[ %MW0 := 1 ]").unwrap(), parse_stmt("%MW0:=1").unwrap());
        assert!(parse_stmt("%MW0 :=").is_err());
        assert!(parse_stmt("hola").is_err());
    }

    #[test]
    fn errores() {
        let v = vars(&[]);
        assert!(eval(&parse_expr("1 / 0").unwrap(), &v).is_err());
        assert!(parse_expr("1 +").is_err());
        assert!(parse_expr("(1").is_err());
        assert!(parse_expr("1 2").is_err());
        assert!(parse_expr("").is_err());
    }

    #[test]
    fn expresiones_reales_y_notacion_exponencial() {
        struct RealEnv;
        impl Env for RealEnv {
            fn read(&self, _: &str) -> Result<i64, String> { Ok(0) }
            fn read_real(&self, operand: &str) -> Result<f64, String> {
                match operand {
                    "%MF0" => Ok(1.25),
                    _ => Err(format!("operando no válido: {operand}")),
                }
            }
        }
        let env = RealEnv;
        let e = parse_expr("%MF0 * 2.0 + 1E-1").unwrap();
        assert!((eval_real(&e, &env).unwrap() - 2.6).abs() < 1e-12);
        assert_eq!(eval(&parse_expr("%MF0 >= 1.2").unwrap(), &env).unwrap(), 1);
    }

    #[test]
    fn not_booleano_y_shift_anidado_con_reales() {
        let v0 = vars(&[("%M0", 0), ("%M1", 1)]);
        assert_eq!(calc("NOT %M0", &v0), 1);
        assert_eq!(calc("NOT %M1", &v0), 0);
        assert_eq!(calc("NOT %MW0:X0", &v0), 1);

        struct RealEnv;
        impl Env for RealEnv {
            fn read(&self, _: &str) -> Result<i64, String> { Ok(0) }
            fn read_real(&self, operand: &str) -> Result<f64, String> {
                match operand {
                    "%MF0" => Ok(1.0),
                    _ => Err(format!("operando no válido: {operand}")),
                }
            }
        }
        let e = parse_expr("SHL(SHL(%MF0, 1), 1)").unwrap();
        assert_eq!(eval(&e, &RealEnv).unwrap(), 4);
    }
}
