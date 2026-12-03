//! Expresiones de los bloques `Comparison` y `Operation`:
//! `%MW1 >= 500`, `%C0.V = 9999`, `%MW0 := %MW1 * 2 + 10`, `INC %MW3`.
//!
//! Todo se calcula con enteros de 64 bits; el ajuste a 16/32 bits al guardar lo
//! hace el simulador. Los reales (`%MF`) todavía no están soportados.

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(i64),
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
            // 1.5 (se trunca)
            if i + 1 < n && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                i += 1;
                while i < n && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let txt: String = chars[start..i].iter().collect();
                let f: f64 = txt.parse().map_err(|_| format!("número inválido: {txt}"))?;
                out.push(Tok::Num(f as i64));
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

/// `true` si la expresión da un resultado lógico (comparaciones y combinaciones).
fn is_bool(e: &Expr) -> bool {
    match e {
        Expr::Bin(op, a, b) => match op {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Gt | BinOp::Le | BinOp::Ge => true,
            BinOp::And | BinOp::Or | BinOp::Xor => is_bool(a) && is_bool(b),
            _ => false,
        },
        Expr::Not(x) => is_bool(x),
        _ => false,
    }
}

fn arg<'a>(name: &str, args: &'a [Expr], n: usize) -> Result<&'a Expr, String> {
    args.get(n)
        .ok_or_else(|| format!("{name}: faltan argumentos"))
}

fn call(name: &str, args: &[Expr], env: &dyn Env) -> Result<i64, String> {
    let x = eval(arg(name, args, 0)?, env)?;
    match name {
        "ABS" => Ok(x.wrapping_abs()),
        "SQRT" => {
            if x < 0 {
                Err("SQRT de un número negativo".to_string())
            } else {
                Ok((x as f64).sqrt() as i64)
            }
        }
        "SHL" | "SHR" | "ROL" | "ROR" => {
            let n = eval(arg(name, args, 1)?, env)?;
            if !(0..=63).contains(&n) {
                return Err(format!("{name}: cantidad de bits fuera de rango ({n})"));
            }
            let n = n as u32;
            Ok(match name {
                "SHL" => x << n,
                "SHR" => x >> n,
                "ROL" => (x as u16).rotate_left(n % 16) as i16 as i64,
                _ => (x as u16).rotate_right(n % 16) as i16 as i64,
            })
        }
        other => Err(format!("función no soportada: {other}")),
    }
}

pub fn eval(e: &Expr, env: &dyn Env) -> Result<i64, String> {
    Ok(match e {
        Expr::Num(n) => *n,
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
}
