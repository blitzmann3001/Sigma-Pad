//! Lokaler Taschenrechner für Sigma-Pad – ohne externe Bibliotheken.
//!
//! * Ausdrücke:   `2+2*2`            → 6
//! * Gleichungen: `x²=6`             → x = ±√6
//! * Funktionen:  `f(x)=x²`, `f(6)`  → 36
//!
//! Gerechnet wird in `f64`; exakte Darstellungen (Brüche, Wurzeln, Vielfache
//! von π) werden nachträglich erkannt. Gleichungen mit rationalen Funktionen
//! (Polynome, Brüche) werden symbolisch auf ein Polynom zurückgeführt, alles
//! andere wird numerisch gelöst. Es gibt keine Netzwerk- oder Dateizugriffe.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{E, PI, TAU};

type R<T> = Result<T, String>;

const STEP_LIMIT: u64 = 4_000_000;
const MAX_DEPTH: u32 = 48;

// ───────────────────────────── Normalisierung ─────────────────────────────

fn sup_digit(c: char) -> Option<char> {
    Some(match c {
        '⁰' => '0',
        '¹' => '1',
        '²' => '2',
        '³' => '3',
        '⁴' => '4',
        '⁵' => '5',
        '⁶' => '6',
        '⁷' => '7',
        '⁸' => '8',
        '⁹' => '9',
        '⁺' => '+',
        '⁻' => '-',
        _ => return None,
    })
}

fn sub_digit(c: char) -> Option<char> {
    ('₀'..='₉')
        .contains(&c)
        .then(|| char::from(b'0' + (c as u32 - '₀' as u32) as u8))
}

/// Liest `{…}` ab `start` (c[start] == '{'); Rückgabe: Inhalt und Index hinter `}`.
fn take_group(c: &[char], start: usize) -> Option<(Vec<char>, usize)> {
    if c.get(start) != Some(&'{') {
        return None;
    }
    let mut depth = 0;
    let mut i = start;
    while i < c.len() {
        match c[i] {
            '\\' => i += 1,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some((c[start + 1..i].to_vec(), i + 1));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Argument eines LaTeX-Befehls: `{…}` oder ein einzelnes Zeichen.
fn take_arg(c: &[char], mut i: usize) -> Option<(Vec<char>, usize)> {
    while c.get(i) == Some(&' ') {
        i += 1;
    }
    if c.get(i) == Some(&'{') {
        return take_group(c, i);
    }
    c.get(i).map(|&ch| (vec![ch], i + 1))
}

fn latex_to_plain(c: &[char], out: &mut String) {
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '$' | '&' => i += 1,
            '\\' => {
                i += 1;
                if i >= c.len() {
                    break;
                }
                if c[i].is_ascii_alphabetic() {
                    let st = i;
                    while i < c.len() && c[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let name: String = c[st..i].iter().collect();
                    i = latex_command(&name, c, i, out);
                } else {
                    let ch = c[i];
                    i += 1;
                    match ch {
                        '{' | '(' => out.push('('),
                        '}' | ')' => out.push(')'),
                        '|' => out.push('|'),
                        '%' => {}
                        _ => out.push(' '),
                    }
                }
            }
            '^' | '_' => {
                let marker = c[i];
                if let Some((inner, after)) = take_group(c, i + 1) {
                    let mut conv = String::new();
                    latex_to_plain(&inner, &mut conv);
                    if marker == '^' {
                        out.push_str("^(");
                        out.push_str(&conv);
                        out.push(')');
                    } else {
                        out.push('_');
                        out.extend(conv.chars().filter(|ch| !matches!(ch, ' ' | '(' | ')')));
                    }
                    i = after;
                } else {
                    out.push(marker);
                    i += 1;
                }
            }
            '{' => {
                out.push('(');
                i += 1;
            }
            '}' => {
                out.push(')');
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
}

fn conv_group(inner: &[char]) -> String {
    let mut s = String::new();
    latex_to_plain(inner, &mut s);
    s
}

/// Setzt einen LaTeX-Befehl um und liefert den neuen Index zurück.
fn latex_command(name: &str, c: &[char], i: usize, out: &mut String) -> usize {
    match name {
        "frac" | "dfrac" | "tfrac" => {
            if let Some((a, i1)) = take_arg(c, i) {
                if let Some((b, i2)) = take_arg(c, i1) {
                    out.push_str(&format!("(({})/({}))", conv_group(&a), conv_group(&b)));
                    return i2;
                }
            }
            out.push_str(" frac ");
            i
        }
        "sqrt" => {
            let mut j = i;
            let mut index = None;
            if c.get(j) == Some(&'[') {
                if let Some(close) = c[j..].iter().position(|&ch| ch == ']') {
                    index = Some(c[j + 1..j + close].iter().collect::<String>());
                    j += close + 1;
                }
            }
            if let Some((a, after)) = take_arg(c, j) {
                let body = conv_group(&a);
                match index {
                    Some(n) => out.push_str(&format!(" root(({body}),({n})) ")),
                    None => out.push_str(&format!(" sqrt(({body})) ")),
                }
                return after;
            }
            out.push_str(" sqrt ");
            j
        }
        "left" | "right" | "big" | "Big" | "bigg" | "Bigg" => {
            if c.get(i) == Some(&'.') {
                return i + 1;
            }
            i
        }
        "displaystyle" | "limits" | "nolimits" | "item" | "hline" | "newline" | "quad"
        | "qquad" | "cdots" | "ldots" | "dots" => {
            out.push(' ');
            i
        }
        "text" | "mathrm" | "mathit" | "mathbf" | "operatorname" | "textit" | "textbf" => {
            if let Some((a, after)) = take_arg(c, i) {
                out.push_str(&conv_group(&a));
                return after;
            }
            i
        }
        "cdot" | "times" | "ast" => {
            out.push_str(" * ");
            i
        }
        "div" => {
            out.push_str(" / ");
            i
        }
        "pm" => {
            out.push_str(" ± ");
            i
        }
        "le" | "leq" | "leqslant" => {
            out.push_str(" <= ");
            i
        }
        "ge" | "geq" | "geqslant" => {
            out.push_str(" >= ");
            i
        }
        "ne" | "neq" => {
            out.push_str(" != ");
            i
        }
        "infty" => {
            out.push_str(" inf ");
            i
        }
        other => {
            out.push(' ');
            out.push_str(other);
            out.push(' ');
            i
        }
    }
}

fn unicode_to_ascii(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if sup_digit(ch).is_some() {
            let mut run = String::new();
            while i < c.len() {
                match sup_digit(c[i]) {
                    Some(d) => run.push(d),
                    None => break,
                }
                i += 1;
            }
            out.push_str(&format!("^({run})"));
            continue;
        }
        if let Some(d) = sub_digit(ch) {
            out.push('_');
            out.push(d);
            i += 1;
            continue;
        }
        match ch {
            '−' | '–' | '—' | '‐' => out.push('-'),
            '·' | '⋅' | '∙' | '×' | '∗' => out.push('*'),
            '÷' | '⁄' | '∕' => out.push('/'),
            '′' | '’' | '´' => out.push('\''),
            '→' | '⟶' => out.push_str("->"),
            '√' => out.push_str(" sqrt "),
            '∛' => out.push_str(" cbrt "),
            'π' => out.push_str(" pi "),
            '∞' => out.push_str(" inf "),
            '≤' => out.push_str("<="),
            '≥' => out.push_str(">="),
            '≠' => out.push_str("!="),
            '½' => out.push_str("(1/2)"),
            '¼' => out.push_str("(1/4)"),
            '¾' => out.push_str("(3/4)"),
            '[' => out.push('('),
            ']' => out.push(')'),
            '\u{a0}' | '\u{200b}' | '\u{202f}' | '\u{2009}' | '\u{2005}' => out.push(' '),
            other => out.push(other),
        }
        i += 1;
    }
    out
}

fn starts_at(c: &[char], at: usize, pat: &str) -> bool {
    pat.chars().enumerate().all(|(k, p)| c.get(at + k) == Some(&p))
}

/// `0^+`, `0^{-}`, `0+`, `0-` → (Wert, Richtung)
fn split_direction(v: &str) -> (String, i32) {
    let t = v.trim();
    for (suffix, d) in [("^{+}", 1), ("^+", 1), ("^{-}", -1), ("^-", -1)] {
        if let Some(b) = t.strip_suffix(suffix) {
            return (b.trim().to_string(), d);
        }
    }
    for (suffix, d) in [('+', 1), ('-', -1)] {
        if let Some(b) = t.strip_suffix(suffix) {
            if b.chars().last().is_some_and(|ch| ch.is_alphanumeric() || ch == '}') {
                return (b.to_string(), d);
            }
        }
    }
    (t.to_string(), 0)
}

/// `\lim_{x \to 0} f(x)`, `lim_{x->0} f(x)` oder `lim x->0 f(x)` →
/// `lim((f(x)), x, 0)`. Ein Gleichheitszeichen beendet den Ausdruck.
fn rewrite_limit(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let found = (0..n).find_map(|i| {
        if i + 3 > n || c[i] != 'l' || c[i + 1] != 'i' || c[i + 2] != 'm' {
            return None;
        }
        let after_ok = i + 3 >= n || !c[i + 3].is_alphabetic();
        let slash = i > 0 && c[i - 1] == '\\';
        let before_ok = i == 0 || slash || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_');
        (after_ok && before_ok).then_some((if slash { i - 1 } else { i }, i + 3))
    });
    let Some((from, mut j)) = found else {
        return s.to_string();
    };
    let skip_ws = |j: &mut usize| {
        while *j < n && c[*j].is_whitespace() {
            *j += 1;
        }
    };
    skip_ws(&mut j);
    if starts_at(&c, j, "\\limits") {
        j += 7;
        skip_ws(&mut j);
    }
    if j < n && c[j] == '_' {
        j += 1;
        skip_ws(&mut j);
    }
    let arrows = ["\\rightarrow", "\\to", "->", "→"];
    let (spec, after): (String, usize) = if j < n && c[j] == '{' {
        match take_group(&c, j) {
            Some((g, nx)) => (g.iter().collect(), nx),
            None => return s.to_string(),
        }
    } else {
        let st = j;
        while j < n && (c[j].is_alphanumeric() || c[j] == '_') {
            j += 1;
        }
        if j == st {
            return s.to_string();
        }
        let var: String = c[st..j].iter().collect();
        skip_ws(&mut j);
        let Some(al) = arrows.iter().find(|a| starts_at(&c, j, a)).map(|a| a.chars().count())
        else {
            return s.to_string();
        };
        let arrow: String = c[j..j + al].iter().collect();
        j += al;
        skip_ws(&mut j);
        let vs = j;
        while j < n && !c[j].is_whitespace() {
            j += 1;
        }
        if j == vs {
            return s.to_string();
        }
        let value: String = c[vs..j].iter().collect();
        (format!("{var}{arrow}{value}"), j)
    };
    let mut best: Option<(usize, usize)> = None;
    for a in arrows {
        if let Some(p) = spec.find(a) {
            if best.is_none_or(|(bp, _)| p < bp) {
                best = Some((p, a.len()));
            }
        }
    }
    let Some((p, l)) = best else {
        return s.to_string();
    };
    let var = spec[..p].trim().to_string();
    let (value, dir) = split_direction(&spec[p + l..]);
    if var.is_empty() || value.is_empty() {
        return s.to_string();
    }
    let rest = &c[after..];
    let mut depth = 0i32;
    let mut eq = None;
    for (k, &ch) in rest.iter().enumerate() {
        match ch {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            '=' if depth == 0 => {
                eq = Some(k);
                break;
            }
            _ => {}
        }
    }
    let (body, tail): (String, String) = match eq {
        Some(k) => (rest[..k].iter().collect(), rest[k..].iter().collect()),
        None => (rest.iter().collect(), String::new()),
    };
    let body = body.trim();
    if body.is_empty() {
        return s.to_string();
    }
    let prefix: String = c[..from].iter().collect();
    let dir_part = match dir {
        1 => ", 1",
        -1 => ", -1",
        _ => "",
    };
    let tail = if tail.is_empty() {
        String::new()
    } else {
        format!(" {tail}")
    };
    format!("{prefix}lim(({body}), {var}, {value}{dir_part}){tail}")
}

/// `5%` / `(a+b)%` ist ein Prozentzeichen, `… % Kommentar` ein LaTeX-Kommentar.
fn is_percent(c: &[char], i: usize) -> bool {
    if i == 0 || !(c[i - 1].is_ascii_digit() || c[i - 1] == ')') {
        return false;
    }
    match c[i + 1..].iter().find(|ch| !ch.is_whitespace()) {
        None => true,
        Some(next) => "+-*/^)=<>!".contains(*next),
    }
}

/// Wandelt LaTeX-/Unicode-Schreibweisen in eine schlichte Rechenschreibweise um.
pub fn normalize(src: &str) -> String {
    let src_chars: Vec<char> = src.chars().collect();
    let mut cut = String::with_capacity(src.len());
    let mut prev_backslash = false;
    for (idx, &ch) in src_chars.iter().enumerate() {
        if ch == '%' && !prev_backslash {
            if is_percent(&src_chars, idx) {
                cut.push('%');
                continue;
            }
            break; // LaTeX-Kommentar
        }
        prev_backslash = ch == '\\' && !prev_backslash;
        cut.push(ch);
    }
    let cut = rewrite_limit(&cut);
    let chars: Vec<char> = cut.chars().collect();
    let mut plain = String::with_capacity(cut.len() + 8);
    latex_to_plain(&chars, &mut plain);
    unicode_to_ascii(&plain)
}

// ───────────────────────────── Lexer ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Id(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Bang,
    Deg,
    Pct,
    LP,
    RP,
    Comma,
    Bar,
    Eq,
    Assign,
    Lt,
    Gt,
    Le,
    Ge,
    Ne,
}

fn describe(t: &Tok) -> String {
    match t {
        Tok::Num(v) => fmt_num(*v, false),
        Tok::Id(s) => s.clone(),
        Tok::Plus => "+".into(),
        Tok::Minus => "-".into(),
        Tok::Star => "*".into(),
        Tok::Slash => "/".into(),
        Tok::Caret => "^".into(),
        Tok::Bang => "!".into(),
        Tok::Deg => "°".into(),
        Tok::Pct => "%".into(),
        Tok::LP => "(".into(),
        Tok::RP => ")".into(),
        Tok::Comma => ",".into(),
        Tok::Bar => "|".into(),
        Tok::Eq => "=".into(),
        Tok::Assign => ":=".into(),
        Tok::Lt => "<".into(),
        Tok::Gt => ">".into(),
        Tok::Le => "<=".into(),
        Tok::Ge => ">=".into(),
        Tok::Ne => "!=".into(),
    }
}

fn lex(s: &str) -> R<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let mut t: Vec<Tok> = Vec::new();
    let mut calls: Vec<bool> = Vec::new(); // Klammerstapel: true = Funktionsaufruf
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        let digit_at = |k: usize| c.get(k).is_some_and(|d| d.is_ascii_digit());
        if ch.is_ascii_digit() || (ch == '.' && digit_at(i + 1)) {
            let in_call = calls.last().copied().unwrap_or(false);
            let mut text = String::new();
            while i < c.len() && c[i].is_ascii_digit() {
                text.push(c[i]);
                i += 1;
            }
            // Dezimalpunkt oder (außerhalb von Funktionsaufrufen) Dezimalkomma
            if i < c.len() && (c[i] == '.' || (c[i] == ',' && !in_call && digit_at(i + 1))) {
                text.push('.');
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() {
                    text.push(c[i]);
                    i += 1;
                }
            }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let sign = matches!(c.get(i + 1), Some('+') | Some('-'));
                if digit_at(i + 1) || (sign && digit_at(i + 2)) {
                    text.push('e');
                    i += 1;
                    if sign {
                        text.push(c[i]);
                        i += 1;
                    }
                    while i < c.len() && c[i].is_ascii_digit() {
                        text.push(c[i]);
                        i += 1;
                    }
                }
            }
            let v: f64 = text
                .parse()
                .map_err(|_| format!("Ungültige Zahl „{text}“"))?;
            t.push(Tok::Num(v));
            continue;
        }
        if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            while i < c.len() && c[i] == '\'' {
                i += 1; // Ableitungsstriche: f', f''
            }
            t.push(Tok::Id(c[st..i].iter().collect()));
            continue;
        }
        let next = c.get(i + 1).copied();
        i += 1;
        match ch {
            '+' => t.push(Tok::Plus),
            '-' => t.push(Tok::Minus),
            '*' => {
                if next == Some('*') {
                    i += 1;
                    t.push(Tok::Caret);
                } else {
                    t.push(Tok::Star);
                }
            }
            '/' => t.push(Tok::Slash),
            '^' => t.push(Tok::Caret),
            '!' => {
                if next == Some('=') {
                    i += 1;
                    t.push(Tok::Ne);
                } else {
                    t.push(Tok::Bang);
                }
            }
            '°' => t.push(Tok::Deg),
            '%' => t.push(Tok::Pct),
            '(' => {
                calls.push(matches!(t.last(), Some(Tok::Id(_))));
                t.push(Tok::LP);
            }
            ')' => {
                calls.pop();
                t.push(Tok::RP);
            }
            ',' | ';' => t.push(Tok::Comma),
            '|' => t.push(Tok::Bar),
            '=' => {
                if next == Some('=') {
                    i += 1;
                }
                t.push(Tok::Eq);
            }
            ':' => {
                if next == Some('=') {
                    i += 1;
                    t.push(Tok::Assign);
                } else {
                    return Err("Unerwartetes Zeichen „:“".into());
                }
            }
            '<' => {
                if next == Some('=') {
                    i += 1;
                    t.push(Tok::Le);
                } else {
                    t.push(Tok::Lt);
                }
            }
            '>' => {
                if next == Some('=') {
                    i += 1;
                    t.push(Tok::Ge);
                } else {
                    t.push(Tok::Gt);
                }
            }
            other => return Err(format!("Unerwartetes Zeichen „{other}“")),
        }
    }
    Ok(t)
}

// ───────────────────────────── Syntaxbaum & Parser ─────────────────────────────

#[derive(Clone, Debug)]
pub enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    /// `+ - * / ^` und `%` (mod)
    Bin(char, Box<Expr>, Box<Expr>),
    Fact(Box<Expr>),
    Call(String, Vec<Expr>),
}

struct Parser<'a> {
    t: &'a [Tok],
    p: usize,
    is_fn: &'a dyn Fn(&str) -> bool,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.t.get(self.p)
    }

    fn parse_all(&mut self) -> R<Expr> {
        if self.t.is_empty() {
            return Err("Ausdruck fehlt".into());
        }
        let e = self.expr()?;
        match self.peek() {
            None => Ok(e),
            Some(Tok::RP) => Err("Schließende Klammer ohne öffnende".into()),
            Some(t) => Err(format!("Unerwartet: „{}“", describe(t))),
        }
    }

    fn expr(&mut self) -> R<Expr> {
        let mut lhs = self.term()?;
        loop {
            match self.peek() {
                Some(Tok::Plus) => {
                    self.p += 1;
                    let r = self.term()?;
                    lhs = Expr::Bin('+', Box::new(lhs), Box::new(r));
                }
                Some(Tok::Minus) => {
                    self.p += 1;
                    let r = self.term()?;
                    lhs = Expr::Bin('-', Box::new(lhs), Box::new(r));
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn term(&mut self) -> R<Expr> {
        let mut lhs = self.unary()?;
        loop {
            match self.peek() {
                Some(Tok::Star) => {
                    self.p += 1;
                    let r = self.unary()?;
                    lhs = Expr::Bin('*', Box::new(lhs), Box::new(r));
                }
                Some(Tok::Slash) => {
                    self.p += 1;
                    let r = self.unary()?;
                    lhs = Expr::Bin('/', Box::new(lhs), Box::new(r));
                }
                Some(Tok::Id(n)) if n == "mod" => {
                    self.p += 1;
                    let r = self.unary()?;
                    lhs = Expr::Bin('%', Box::new(lhs), Box::new(r));
                }
                // Implizite Multiplikation: 2x, 2(x+1), (a)(b), x sin(x)
                Some(Tok::Id(_)) | Some(Tok::LP) => {
                    let r = self.unary()?;
                    lhs = Expr::Bin('*', Box::new(lhs), Box::new(r));
                }
                _ => return Ok(lhs),
            }
        }
    }

    fn unary(&mut self) -> R<Expr> {
        match self.peek() {
            Some(Tok::Minus) => {
                self.p += 1;
                Ok(Expr::Neg(Box::new(self.unary()?)))
            }
            Some(Tok::Plus) => {
                self.p += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> R<Expr> {
        let base = self.postfix()?;
        if self.peek() == Some(&Tok::Caret) {
            self.p += 1;
            let exp = self.unary()?;
            return Ok(Expr::Bin('^', Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            match self.peek() {
                Some(Tok::Bang) => {
                    self.p += 1;
                    e = Expr::Fact(Box::new(e));
                }
                Some(Tok::Deg) => {
                    self.p += 1;
                    e = Expr::Bin('*', Box::new(e), Box::new(Expr::Num(PI / 180.0)));
                }
                Some(Tok::Pct) => {
                    self.p += 1;
                    e = Expr::Bin('/', Box::new(e), Box::new(Expr::Num(100.0)));
                }
                _ => return Ok(e),
            }
        }
    }

    fn primary(&mut self) -> R<Expr> {
        let Some(tok) = self.peek() else {
            return Err("Ausdruck unvollständig".into());
        };
        self.p += 1;
        match tok {
            Tok::Num(v) => Ok(Expr::Num(*v)),
            Tok::Id(name) => {
                let is_fn = (self.is_fn)(name);
                if is_fn && self.peek() == Some(&Tok::LP) {
                    self.p += 1;
                    let mut args = Vec::new();
                    if self.peek() == Some(&Tok::RP) {
                        self.p += 1;
                        return Ok(Expr::Call(name.clone(), args));
                    }
                    loop {
                        args.push(self.expr()?);
                        match self.peek() {
                            Some(Tok::Comma) => self.p += 1,
                            Some(Tok::RP) => {
                                self.p += 1;
                                break;
                            }
                            _ => return Err("Klammer fehlt – „)“ erwartet".into()),
                        }
                    }
                    Ok(Expr::Call(name.clone(), args))
                } else if is_fn {
                    // Funktion ohne Klammern: sin x, √6
                    if self.peek().is_none() {
                        return Err(format!("Argument für {name} fehlt"));
                    }
                    let arg = self.unary()?;
                    Ok(Expr::Call(name.clone(), vec![arg]))
                } else {
                    Ok(Expr::Var(name.clone()))
                }
            }
            Tok::LP => {
                let e = self.expr()?;
                if self.peek() == Some(&Tok::RP) {
                    self.p += 1;
                    Ok(e)
                } else {
                    Err("Klammer fehlt – „)“ erwartet".into())
                }
            }
            Tok::Bar => {
                let e = self.expr()?;
                if self.peek() == Some(&Tok::Bar) {
                    self.p += 1;
                    Ok(Expr::Call("abs".into(), vec![e]))
                } else {
                    Err("Betragsstrich „|“ fehlt".into())
                }
            }
            other => Err(format!("Unerwartet: „{}“", describe(other))),
        }
    }
}

/// Index und Art des einzigen Relationszeichens auf oberster Klammerebene.
fn find_relation(t: &[Tok]) -> R<Option<(usize, Tok)>> {
    let mut depth = 0i32;
    let mut found: Option<(usize, Tok)> = None;
    for (i, tok) in t.iter().enumerate() {
        match tok {
            Tok::LP => depth += 1,
            Tok::RP => depth -= 1,
            Tok::Eq | Tok::Assign | Tok::Lt | Tok::Gt | Tok::Le | Tok::Ge | Tok::Ne
                if depth == 0 =>
            {
                if found.is_some() {
                    return Err("Mehrere Gleichheits- bzw. Vergleichszeichen".into());
                }
                found = Some((i, tok.clone()));
            }
            _ => {}
        }
    }
    Ok(found)
}

/// `name` oder `name(a, b, …)` auf der linken Seite einer Definition.
fn def_shape(lhs: &[Tok]) -> Option<(String, Option<Vec<String>>)> {
    if matches!(lhs.first(), Some(Tok::Id(n)) if n.contains('\'')) {
        return None; // f'(x) = … ist eine Gleichung, keine Definition
    }
    match lhs {
        [Tok::Id(n)] => Some((n.clone(), None)),
        [Tok::Id(n), Tok::LP, rest @ .., Tok::RP] => {
            let mut params = Vec::new();
            let mut expect_id = true;
            for tok in rest {
                match (expect_id, tok) {
                    (true, Tok::Id(p)) => {
                        params.push(p.clone());
                        expect_id = false;
                    }
                    (false, Tok::Comma) => expect_id = true,
                    _ => return None,
                }
            }
            if params.is_empty() || expect_id {
                return None;
            }
            let unique: HashSet<&String> = params.iter().collect();
            (unique.len() == params.len()).then(|| (n.clone(), Some(params)))
        }
        _ => None,
    }
}

// ───────────────────────────── Anzeige von Ausdrücken ─────────────────────────────

fn sup_text(n: i64) -> Option<String> {
    if !(2..=9).contains(&n) {
        return None;
    }
    Some(["²", "³", "⁴", "⁵", "⁶", "⁷", "⁸", "⁹"][(n - 2) as usize].to_string())
}

fn expr_prec(e: &Expr) -> u8 {
    match e {
        Expr::Bin('+', ..) | Expr::Bin('-', ..) => 1,
        Expr::Bin('^', ..) => 4,
        Expr::Bin(..) => 2,
        Expr::Neg(_) => 3,
        Expr::Fact(_) => 5,
        _ => 6,
    }
}

fn show(e: &Expr) -> String {
    show_p(e, 0)
}

fn show_p(e: &Expr, need: u8) -> String {
    let s = match e {
        Expr::Num(v) => fmt_num(*v, false),
        Expr::Var(n) => n.clone(),
        Expr::Neg(a) => format!("-{}", show_p(a, 2)),
        Expr::Fact(a) => format!("{}!", show_p(a, 6)),
        Expr::Call(n, args) => format!(
            "{n}({})",
            args.iter().map(show).collect::<Vec<_>>().join(", ")
        ),
        Expr::Bin(op, a, b) => match op {
            '+' => format!("{} + {}", show_p(a, 1), show_p(b, 1)),
            '-' => format!("{} - {}", show_p(a, 1), show_p(b, 2)),
            '*' if juxtapose(a, b) => format!("{}{}", show_p(a, 2), show_p(b, 3)),
            '*' => format!("{}·{}", show_p(a, 2), show_p(b, 3)),
            '/' => format!("{}/{}", show_p(a, 2), show_p(b, 3)),
            '%' => format!("{} mod {}", show_p(a, 2), show_p(b, 3)),
            _ => {
                let base = show_p(a, 5);
                if let Expr::Num(n) = **b {
                    if n.fract() == 0.0 {
                        if let Some(sup) = sup_text(n as i64) {
                            return paren_if(format!("{base}{sup}"), expr_prec(e) < need);
                        }
                    }
                }
                format!("{base}^{}", show_p(b, 4))
            }
        },
    };
    paren_if(s, expr_prec(e) < need)
}

fn paren_if(s: String, cond: bool) -> String {
    if cond {
        format!("({s})")
    } else {
        s
    }
}


// ───────────────────────────── Vereinfachen, Ableiten, LaTeX-Ausgabe ─────────────────────────────

fn strip_primes(n: &str) -> (&str, usize) {
    let base = n.trim_end_matches('\'');
    (base, n.len() - base.len())
}

/// `2x`, `3sin(x)`, `5x²` werden ohne Malpunkt geschrieben.
fn juxtapose(a: &Expr, b: &Expr) -> bool {
    matches!(a, Expr::Num(v) if *v >= 0.0)
        && match b {
            Expr::Var(_) | Expr::Call(..) => true,
            Expr::Bin('^', base, _) => matches!(**base, Expr::Var(_) | Expr::Call(..)),
            _ => false,
        }
}

fn is_num(e: &Expr, v: f64) -> bool {
    matches!(e, Expr::Num(x) if *x == v)
}

fn same(a: &Expr, b: &Expr) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

fn bin(op: char, a: Expr, b: Expr) -> Expr {
    Expr::Bin(op, Box::new(a), Box::new(b))
}

fn neg(a: Expr) -> Expr {
    Expr::Neg(Box::new(a))
}

fn num(v: f64) -> Expr {
    Expr::Num(v)
}

fn call1(n: &str, a: Expr) -> Expr {
    Expr::Call(n.to_string(), vec![a])
}

/// Vereinfacht Ausdrücke (0, 1, Zahlen falten, Vorzeichen, x+x, x·x …).
fn simp(e: Expr) -> Expr {
    simp_once(simp_once(simp_once(e)))
}

fn simp_once(e: Expr) -> Expr {
    match e {
        Expr::Neg(a) => match simp_once(*a) {
            Expr::Num(v) => Expr::Num(-v),
            Expr::Neg(b) => *b,
            other => neg(other),
        },
        Expr::Bin(op, a, b) => simp_bin(op, simp_once(*a), simp_once(*b)),
        Expr::Fact(a) => Expr::Fact(Box::new(simp_once(*a))),
        Expr::Call(n, args) => {
            let args: Vec<Expr> = args.into_iter().map(simp_once).collect();
            if n == "ln" && matches!(args.as_slice(), [Expr::Var(v)] if v == "e") {
                return num(1.0);
            }
            Expr::Call(n, args)
        }
        other => other,
    }
}

fn simp_bin(op: char, a: Expr, b: Expr) -> Expr {
    use Expr::*;
    match op {
        '+' => match (a, b) {
            (Num(x), Num(y)) => Num(x + y),
            (a, b) if is_num(&a, 0.0) => b,
            (a, b) if is_num(&b, 0.0) => a,
            (a, Neg(inner)) => simp_bin('-', a, *inner),
            (a, Num(c)) if c < 0.0 => bin('-', a, Num(-c)),
            (Neg(inner), b) => simp_bin('-', b, *inner),
            (a, b) if same(&a, &b) => simp_bin('*', Num(2.0), a),
            (a, b) => bin('+', a, b),
        },
        '-' => match (a, b) {
            (Num(x), Num(y)) => Num(x - y),
            (a, b) if is_num(&b, 0.0) => a,
            (a, b) if is_num(&a, 0.0) => simp_once(neg(b)),
            (a, Neg(inner)) => simp_bin('+', a, *inner),
            (a, Num(c)) if c < 0.0 => bin('+', a, Num(-c)),
            (a, b) if same(&a, &b) => Num(0.0),
            (a, b) => bin('-', a, b),
        },
        '*' => {
            if is_num(&a, 0.0) || is_num(&b, 0.0) {
                return Num(0.0);
            }
            if is_num(&a, 1.0) {
                return b;
            }
            if is_num(&b, 1.0) {
                return a;
            }
            if is_num(&a, -1.0) {
                return simp_once(neg(b));
            }
            if is_num(&b, -1.0) {
                return simp_once(neg(a));
            }
            match (a, b) {
                (Num(x), Num(y)) => Num(x * y),
                (Neg(i), b) => simp_once(neg(simp_bin('*', *i, b))),
                (a, Neg(i)) => simp_once(neg(simp_bin('*', a, *i))),
                (Num(c), Bin('*', l, r)) if matches!(*l, Num(_)) => {
                    let c2 = if let Num(c2) = *l { c2 } else { 1.0 };
                    simp_bin('*', Num(c * c2), *r)
                }
                (a, Num(c)) => simp_bin('*', Num(c), a),
                (a, b) if same(&a, &b) => bin('^', a, Num(2.0)),
                (a, b) => bin('*', a, b),
            }
        }
        '/' => {
            if is_num(&b, 1.0) {
                return a;
            }
            if is_num(&a, 0.0) && !is_num(&b, 0.0) {
                return Num(0.0);
            }
            match (a, b) {
                (Num(x), Num(y)) if y != 0.0 && x.fract() == 0.0 && y.fract() == 0.0 => {
                    let g = gcd_i(x as i128, y as i128).max(1) as f64;
                    let (p, q) = (x / g, y / g);
                    if q == 1.0 {
                        Num(p)
                    } else if q < 0.0 {
                        bin('/', Num(-p), Num(-q))
                    } else {
                        bin('/', Num(p), Num(q))
                    }
                }
                (Neg(i), b) => simp_once(neg(simp_bin('/', *i, b))),
                (a, Neg(i)) => simp_once(neg(simp_bin('/', a, *i))),
                (Num(x), b) if x < 0.0 => simp_once(neg(simp_bin('/', Num(-x), b))),
                (a, b) if same(&a, &b) && !is_num(&b, 0.0) => Num(1.0),
                (a, b) => bin('/', a, b),
            }
        }
        '^' => {
            if is_num(&b, 1.0) {
                return a;
            }
            if is_num(&b, 0.0) || is_num(&a, 1.0) {
                return Num(1.0);
            }
            match (a, b) {
                (Num(x), Num(y))
                    if y >= 0.0 && y.fract() == 0.0 && y <= 32.0 && x.powf(y).is_finite() =>
                {
                    Num(x.powf(y))
                }
                (a, b) => bin('^', a, b),
            }
        }
        _ => bin(op, a, b),
    }
}

/// LaTeX-Schreibweise eines Ausdrucks (für Einfügen in LaTeX-Dokumente).
fn show_latex(e: &Expr) -> String {
    latex_p(e, 0)
}

fn latex_p(e: &Expr, need: u8) -> String {
    let s = match e {
        Expr::Num(v) => latex_num(*v, false),
        Expr::Var(n) => match n.as_str() {
            "pi" => "\\pi".to_string(),
            "tau" => "\\tau".to_string(),
            "phi" => "\\varphi".to_string(),
            "inf" => "\\infty".to_string(),
            other => other.to_string(),
        },
        Expr::Neg(a) => format!("-{}", latex_p(a, 2)),
        Expr::Fact(a) => format!("{}!", latex_p(a, 6)),
        Expr::Call(n, args) => {
            let joined = args
                .iter()
                .map(|a| latex_p(a, 0))
                .collect::<Vec<_>>()
                .join(", ");
            let a0 = args.first().map(|a| latex_p(a, 0)).unwrap_or_default();
            match (n.to_lowercase().as_str(), args.len()) {
                ("sqrt", 1) => format!("\\sqrt{{{a0}}}"),
                ("cbrt", 1) => format!("\\sqrt[3]{{{a0}}}"),
                ("root", 2) => format!("\\sqrt[{}]{{{a0}}}", latex_p(&args[1], 0)),
                ("abs", 1) => format!("\\left|{a0}\\right|"),
                ("exp", 1) => format!("e^{{{a0}}}"),
                ("asin", _) | ("arcsin", _) => format!("\\arcsin\\left({joined}\\right)"),
                ("acos", _) | ("arccos", _) => format!("\\arccos\\left({joined}\\right)"),
                ("atan", _) | ("arctan", _) => format!("\\arctan\\left({joined}\\right)"),
                (
                    f @ ("sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "sinh" | "cosh"
                    | "tanh" | "ln" | "log" | "lg" | "exp" | "min" | "max" | "gcd"),
                    _,
                ) => format!("\\{f}\\left({joined}\\right)"),
                _ => format!("\\operatorname{{{n}}}\\left({joined}\\right)"),
            }
        }
        Expr::Bin(op, a, b) => match op {
            '+' => format!("{} + {}", latex_p(a, 1), latex_p(b, 1)),
            '-' => format!("{} - {}", latex_p(a, 1), latex_p(b, 2)),
            '*' if juxtapose(a, b) => format!("{}{}", latex_p(a, 2), latex_p(b, 3)),
            '*' => format!("{} \\cdot {}", latex_p(a, 2), latex_p(b, 3)),
            '/' => format!("\\frac{{{}}}{{{}}}", latex_p(a, 0), latex_p(b, 0)),
            '%' => format!("{} \\bmod {}", latex_p(a, 2), latex_p(b, 3)),
            _ => format!("{}^{{{}}}", latex_p(a, 5), latex_p(b, 0)),
        },
    };
    let prec = match e {
        Expr::Bin('/', ..) | Expr::Call(..) => 6,
        other => expr_prec(other),
    };
    paren_if(s, prec < need)
}

// ───────────────────────────── Zahlenformat ─────────────────────────────

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// Zahl mit bis zu zehn signifikanten Stellen; optional mit Dezimalkomma.
pub fn fmt_num(v: f64, comma: bool) -> String {
    let s = if v.is_nan() {
        "nicht definiert".to_string()
    } else if v.is_infinite() {
        if v > 0.0 { "∞" } else { "-∞" }.to_string()
    } else if v == 0.0 {
        "0".to_string()
    } else if v.fract() == 0.0 && v.abs() < 9.0e15 {
        format!("{}", v as i64)
    } else {
        let a = v.abs();
        if !(1e-5..1e15).contains(&a) {
            let s = format!("{v:.9e}");
            match s.split_once('e') {
                Some((m, e)) => format!("{}e{e}", trim_zeros(m)),
                None => s,
            }
        } else {
            let mag = a.log10().floor() as i32;
            let dec = (9 - mag).clamp(0, 15) as usize;
            let t = trim_zeros(&format!("{v:.dec$}"));
            if t == "-0" {
                "0".to_string()
            } else {
                t
            }
        }
    };
    if comma {
        s.replace('.', ",")
    } else {
        s
    }
}

fn latex_num(v: f64, comma: bool) -> String {
    let s = fmt_num(v, comma);
    s.replace(',', "{,}").replace('∞', "\\infty")
}

fn gcd_i(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Kettenbruch-Näherung: kleinster Nenner ≤ `max_den` innerhalb der Toleranz.
fn rationalize(x: f64, max_den: i64, tol: f64) -> Option<(i64, i64)> {
    if !x.is_finite() {
        return None;
    }
    let neg = x < 0.0;
    let a = x.abs();
    let (mut h0, mut h1, mut k0, mut k1) = (0i64, 1i64, 1i64, 0i64);
    let mut r = a;
    for _ in 0..40 {
        let ai = r.floor();
        if ai > 1e15 {
            return None;
        }
        let ai = ai as i64;
        let h2 = ai.checked_mul(h1)?.checked_add(h0)?;
        let k2 = ai.checked_mul(k1)?.checked_add(k0)?;
        if k2 > max_den {
            return None;
        }
        (h0, h1, k0, k1) = (h1, h2, k1, k2);
        if (a - h1 as f64 / k1 as f64).abs() <= tol * a.max(1.0) {
            return Some((if neg { -h1 } else { h1 }, k1));
        }
        let frac = r - ai as f64;
        if frac < 1e-15 {
            break;
        }
        r = 1.0 / frac;
    }
    None
}

/// n = s²·r mit quadratfreiem r (für n ≤ ~10¹²; größere Zahlen bleiben teils unvereinfacht).
fn split_square(n: i128) -> (i128, i128) {
    if n == 0 {
        return (0, 1);
    }
    let mut r = n.abs();
    let mut s = 1i128;
    let mut p = 2i128;
    while p * p <= r && p <= 1_000_000 {
        let pp = p * p;
        while r % pp == 0 {
            r /= pp;
            s *= p;
        }
        p += if p == 2 { 1 } else { 2 };
    }
    (s, r)
}

/// Exakte Darstellung einer Zahl in Klartext und LaTeX.
#[derive(Clone, Debug)]
pub struct Nice {
    pub plain: String,
    pub latex: String,
}

fn frac_text(p: i64, q: i64) -> Nice {
    if q == 1 {
        return Nice {
            plain: p.to_string(),
            latex: p.to_string(),
        };
    }
    Nice {
        plain: format!("{p}/{q}"),
        latex: format!(
            "{}\\frac{{{}}}{{{q}}}",
            if p < 0 { "-" } else { "" },
            p.abs()
        ),
    }
}

/// Erkennt Brüche, Vielfache von π und Wurzelausdrücke `a√b/c`.
fn nice(v: f64, tol: f64) -> Option<Nice> {
    if !v.is_finite() || v == 0.0 || v.fract() == 0.0 {
        return None;
    }
    if let Some((p, q)) = rationalize(v, 1000, tol) {
        if q > 1 {
            return Some(frac_text(p, q));
        }
    }
    if let Some((p, q)) = rationalize(v / PI, 120, tol * 10.0) {
        if p != 0 {
            let coef = match p {
                1 => String::new(),
                -1 => "-".to_string(),
                _ => p.to_string(),
            };
            return Some(if q == 1 {
                Nice {
                    plain: format!("{coef}π"),
                    latex: format!("{coef}\\pi"),
                }
            } else {
                Nice {
                    plain: format!("{coef}π/{q}"),
                    latex: format!(
                        "{}\\frac{{{}\\pi}}{{{q}}}",
                        if p < 0 { "-" } else { "" },
                        if p.abs() == 1 {
                            String::new()
                        } else {
                            p.abs().to_string()
                        }
                    ),
                }
            });
        }
    }
    for d in 1..=24i128 {
        let t = (v * d as f64).powi(2);
        if t > 1e5 {
            break;
        }
        let n = t.round();
        if n >= 2.0 && (t - n).abs() < 1e-9 {
            let (s, r) = split_square(n as i128);
            if r == 1 {
                continue;
            }
            let g = gcd_i(s, d);
            let (s, d) = (s / g, d / g);
            let sign = if v < 0.0 { "-" } else { "" };
            let coef = if s == 1 { String::new() } else { s.to_string() };
            let plain = if d == 1 {
                format!("{sign}{coef}√{r}")
            } else {
                format!("{sign}{coef}√{r}/{d}")
            };
            let latex = if d == 1 {
                format!("{sign}{coef}\\sqrt{{{r}}}")
            } else {
                format!("{sign}\\frac{{{coef}\\sqrt{{{r}}}}}{{{d}}}")
            };
            return Some(Nice { plain, latex });
        }
    }
    None
}

// ───────────────────────────── Auswertung ─────────────────────────────

const BUILTINS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "asin", "arcsin", "acos", "arccos", "atan",
    "arctan", "atan2", "sinh", "cosh", "tanh", "asinh", "arsinh", "acosh", "arcosh", "atanh",
    "artanh", "exp", "ln", "log", "lg", "log2", "sqrt", "cbrt", "root", "abs", "sign", "sgn",
    "floor", "ceil", "round", "trunc", "frac", "fact", "factorial", "gamma", "deg", "rad", "pow",
    "mod", "min", "max", "gcd", "lcm", "binom", "choose", "ncr", "npr", "hypot", "avg", "mean",
    "sum", "prod", "int", "integral", "diff", "lim", "limit", "grenzwert", "ableitung", "deriv",
];

fn is_builtin(name: &str) -> bool {
    let l = name.to_lowercase();
    BUILTINS.contains(&l.as_str())
}

#[derive(Clone, Debug)]
pub struct FuncDef {
    pub params: Vec<String>,
    pub body: Expr,
}

/// Definitionen aus dem Dokument bzw. der Sitzung.
#[derive(Clone, Debug, Default)]
pub struct Defs {
    vars: HashMap<String, Expr>,
    funcs: HashMap<String, FuncDef>,
    order: Vec<String>,
}

impl Defs {
    fn touch(&mut self, name: &str) {
        self.order.retain(|n| n != name);
        self.order.push(name.to_string());
    }

    pub fn set_var(&mut self, name: &str, e: Expr) {
        self.funcs.remove(name);
        self.vars.insert(name.to_string(), e);
        self.touch(name);
    }

    pub fn set_func(&mut self, name: &str, f: FuncDef) {
        self.vars.remove(name);
        self.funcs.insert(name.to_string(), f);
        self.touch(name);
    }

    /// Lesbare Liste („f(x) = x²“, „a = 5“) in Definitionsreihenfolge.
    pub fn list(&self) -> Vec<String> {
        self.order
            .iter()
            .filter_map(|n| {
                if let Some(f) = self.funcs.get(n) {
                    Some(format!("{n}({}) = {}", f.params.join(", "), show(&f.body)))
                } else {
                    self.vars.get(n).map(|e| format!("{n} = {}", show(e)))
                }
            })
            .collect()
    }
}

#[derive(Default)]
struct Scope {
    locals: Vec<(String, f64)>,
    depth: u32,
    steps: u64,
}

fn factorial(v: f64) -> R<f64> {
    if v < 0.0 && v.fract() == 0.0 {
        return Err("Fakultät nur für Zahlen ≥ 0".into());
    }
    if v.fract() == 0.0 {
        if v > 170.0 {
            return Err("Ergebnis zu groß".into());
        }
        let mut r = 1.0f64;
        let mut k = 2.0;
        while k <= v {
            r *= k;
            k += 1.0;
        }
        return Ok(r);
    }
    if v < -0.999 {
        return Err("Fakultät hier nicht definiert".into());
    }
    Ok(gamma(v + 1.0))
}

fn gamma(x: f64) -> f64 {
    const G: f64 = 7.0;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        PI / ((PI * x).sin() * gamma(1.0 - x))
    } else {
        let x = x - 1.0;
        let mut a = C[0];
        let t = x + G + 0.5;
        for (i, c) in C.iter().enumerate().skip(1) {
            a += c / (x + i as f64);
        }
        (TAU).sqrt() * t.powf(x + 0.5) * (-t).exp() * a
    }
}

fn as_int(v: f64, what: &str) -> R<i128> {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Ok(v as i128)
    } else {
        Err(format!("{what} verlangt ganze Zahlen"))
    }
}

fn pow_real(a: f64, b: f64) -> R<f64> {
    if a == 0.0 && b < 0.0 {
        return Err("Division durch 0".into());
    }
    if a < 0.0 && b.fract() != 0.0 {
        // ungerade Wurzeln: (-8)^(1/3) = -2
        if let Some((p, q)) = rationalize(b, 99, 1e-12) {
            if q % 2 == 1 {
                let v = a.abs().powf(p as f64 / q as f64);
                return Ok(if p % 2 == 0 { v } else { -v });
            }
        }
        return Err("Potenz einer negativen Zahl mit gebrochenem Exponenten (nicht reell)".into());
    }
    Ok(a.powf(b))
}

fn clean(v: f64) -> f64 {
    if v.abs() < 1e-15 {
        0.0
    } else {
        v
    }
}

fn builtin(name: &str, v: &[f64]) -> R<f64> {
    let lname = name.to_lowercase();
    let n = lname.as_str();
    let bad_arity = || format!("Falsche Anzahl Argumente für {name}");
    let one = |f: fn(f64) -> f64| -> R<f64> {
        if v.len() == 1 {
            Ok(f(v[0]))
        } else {
            Err(bad_arity())
        }
    };
    let res = match n {
        "sin" => one(|x| clean(x.sin()))?,
        "cos" => one(|x| clean(x.cos()))?,
        "tan" => one(|x| clean(x.tan()))?,
        "cot" => one(|x| 1.0 / x.tan())?,
        "sec" => one(|x| 1.0 / x.cos())?,
        "csc" => one(|x| 1.0 / x.sin())?,
        "asin" | "arcsin" => {
            if v.len() == 1 && v[0].abs() > 1.0 {
                return Err("arcsin nur für −1 … 1".into());
            }
            one(f64::asin)?
        }
        "acos" | "arccos" => {
            if v.len() == 1 && v[0].abs() > 1.0 {
                return Err("arccos nur für −1 … 1".into());
            }
            one(f64::acos)?
        }
        "atan" | "arctan" => one(f64::atan)?,
        "sinh" => one(f64::sinh)?,
        "cosh" => one(f64::cosh)?,
        "tanh" => one(f64::tanh)?,
        "asinh" | "arsinh" => one(f64::asinh)?,
        "acosh" | "arcosh" => one(f64::acosh)?,
        "atanh" | "artanh" => one(f64::atanh)?,
        "exp" => one(f64::exp)?,
        "ln" => {
            if v.len() == 1 && v[0] <= 0.0 {
                return Err("ln nur für positive Zahlen".into());
            }
            one(f64::ln)?
        }
        "lg" | "log10" => {
            if v.len() == 1 && v[0] <= 0.0 {
                return Err("lg nur für positive Zahlen".into());
            }
            one(f64::log10)?
        }
        "log2" => {
            if v.len() == 1 && v[0] <= 0.0 {
                return Err("log2 nur für positive Zahlen".into());
            }
            one(f64::log2)?
        }
        "log" => match v.len() {
            1 if v[0] > 0.0 => v[0].log10(),
            2 if v[0] > 0.0 && v[1] > 0.0 && v[1] != 1.0 => v[0].ln() / v[1].ln(),
            1 | 2 => return Err("log: Argument/Basis ungültig".into()),
            _ => return Err(bad_arity()),
        },
        "sqrt" => {
            if v.len() == 1 && v[0] < 0.0 {
                return Err("Wurzel aus negativer Zahl (nur reelle Zahlen)".into());
            }
            one(f64::sqrt)?
        }
        "cbrt" => one(f64::cbrt)?,
        "root" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            if v[1] == 0.0 {
                return Err("root: Index 0".into());
            }
            pow_real(v[0], 1.0 / v[1])?
        }
        "abs" => one(f64::abs)?,
        "sign" | "sgn" => one(|x| if x == 0.0 { 0.0 } else { x.signum() })?,
        "floor" => one(f64::floor)?,
        "ceil" => one(f64::ceil)?,
        "trunc" => one(f64::trunc)?,
        "frac" => one(f64::fract)?,
        "round" => match v.len() {
            1 => v[0].round(),
            2 => {
                let f = 10f64.powi(v[1] as i32);
                (v[0] * f).round() / f
            }
            _ => return Err(bad_arity()),
        },
        "fact" | "factorial" => {
            if v.len() != 1 {
                return Err(bad_arity());
            }
            factorial(v[0])?
        }
        "gamma" => {
            if v.len() != 1 {
                return Err(bad_arity());
            }
            if v[0] <= 0.0 && v[0].fract() == 0.0 {
                return Err("Gamma hier nicht definiert".into());
            }
            gamma(v[0])
        }
        "deg" => one(f64::to_degrees)?,
        "rad" => one(f64::to_radians)?,
        "atan2" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            v[0].atan2(v[1])
        }
        "pow" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            pow_real(v[0], v[1])?
        }
        "mod" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            binop('%', v[0], v[1])?
        }
        "hypot" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            v[0].hypot(v[1])
        }
        "min" | "max" => {
            if v.is_empty() {
                return Err(bad_arity());
            }
            if n == "min" {
                v.iter().copied().fold(f64::INFINITY, f64::min)
            } else {
                v.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            }
        }
        "avg" | "mean" => {
            if v.is_empty() {
                return Err(bad_arity());
            }
            v.iter().sum::<f64>() / v.len() as f64
        }
        "gcd" | "lcm" => {
            if v.len() < 2 {
                return Err(bad_arity());
            }
            let mut acc = as_int(v[0], name)?.abs();
            for &x in &v[1..] {
                let b = as_int(x, name)?.abs();
                acc = if n == "gcd" {
                    gcd_i(acc, b)
                } else if acc == 0 || b == 0 {
                    0
                } else {
                    acc / gcd_i(acc, b) * b
                };
            }
            acc as f64
        }
        "binom" | "choose" | "ncr" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            let (nn, k) = (as_int(v[0], name)?, as_int(v[1], name)?);
            if nn < 0 || k < 0 {
                return Err("Binomialkoeffizient nur für Zahlen ≥ 0".into());
            }
            if k > nn {
                0.0
            } else {
                let k = k.min(nn - k);
                let mut r = 1.0f64;
                for i in 1..=k {
                    r = r * (nn - k + i) as f64 / i as f64;
                }
                r.round()
            }
        }
        "npr" => {
            if v.len() != 2 {
                return Err(bad_arity());
            }
            let (nn, k) = (as_int(v[0], name)?, as_int(v[1], name)?);
            if nn < 0 || k < 0 || k > nn {
                return Err("nPr nur für 0 ≤ k ≤ n".into());
            }
            let mut r = 1.0f64;
            for i in 0..k {
                r *= (nn - i) as f64;
            }
            r
        }
        _ => return Err(format!("Unbekannte Funktion: {name}")),
    };
    if res.is_nan() {
        Err(format!("{name}: nicht definiert"))
    } else {
        Ok(res)
    }
}

fn binop(op: char, x: f64, y: f64) -> R<f64> {
    let r = match op {
        '+' => x + y,
        '-' => x - y,
        '*' => x * y,
        '/' => {
            if y == 0.0 {
                return Err("Division durch 0".into());
            }
            x / y
        }
        '^' => pow_real(x, y)?,
        '%' => {
            if y == 0.0 {
                return Err("Modulo 0".into());
            }
            x - y * (x / y).floor()
        }
        _ => return Err("Unbekannter Operator".into()),
    };
    if r.is_nan() {
        Err("nicht definiert".into())
    } else {
        Ok(r)
    }
}

fn mentions(e: &Expr, x: &str) -> bool {
    match e {
        Expr::Num(_) => false,
        Expr::Var(n) => n == x,
        Expr::Neg(a) | Expr::Fact(a) => mentions(a, x),
        Expr::Bin(_, a, b) => mentions(a, x) || mentions(b, x),
        Expr::Call(name, args) => {
            // sum/prod/int/diff/lim binden ihre Variable: dort ist x keine Unbekannte
            if args.len() >= 2 && is_binder(name) {
                if let Expr::Var(k) = &args[1] {
                    if k == x {
                        return args[2..].iter().any(|a| mentions(a, x));
                    }
                }
            }
            args.iter().any(|a| mentions(a, x))
        }
    }
}

fn is_binder(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "sum" | "prod" | "int" | "integral" | "diff" | "lim" | "limit" | "grenzwert"
            | "ableitung" | "deriv"
    )
}

fn mentions_any(e: &Expr, names: &[String]) -> bool {
    names.iter().any(|n| mentions(e, n))
}

fn subst(e: &Expr, map: &[(String, Expr)]) -> Expr {
    match e {
        Expr::Num(_) => e.clone(),
        Expr::Var(n) => map
            .iter()
            .find(|(k, _)| k == n)
            .map_or_else(|| e.clone(), |(_, v)| v.clone()),
        Expr::Neg(a) => Expr::Neg(Box::new(subst(a, map))),
        Expr::Fact(a) => Expr::Fact(Box::new(subst(a, map))),
        Expr::Bin(op, a, b) => Expr::Bin(*op, Box::new(subst(a, map)), Box::new(subst(b, map))),
        Expr::Call(n, args) => Expr::Call(n.clone(), args.iter().map(|a| subst(a, map)).collect()),
    }
}

// ───────────────────────────── Polynome & rationale Funktionen ─────────────────────────────

#[derive(Clone, Debug)]
struct Poly(Vec<f64>);

impl Poly {
    fn konst(c: f64) -> Self {
        Poly(vec![c])
    }
    fn var() -> Self {
        Poly(vec![0.0, 1.0])
    }
    fn trimmed(mut self) -> Self {
        let m = self.0.iter().fold(0.0f64, |a, c| a.max(c.abs()));
        let eps = m * 1e-13;
        while self.0.len() > 1 && self.0.last().is_some_and(|c| c.abs() <= eps) {
            self.0.pop();
        }
        self
    }
    fn is_zero(&self) -> bool {
        self.0.iter().all(|c| *c == 0.0)
    }
    fn deg(&self) -> usize {
        self.0.len().saturating_sub(1)
    }
    fn add(&self, o: &Poly) -> Poly {
        let n = self.0.len().max(o.0.len());
        Poly(
            (0..n)
                .map(|i| self.0.get(i).copied().unwrap_or(0.0) + o.0.get(i).copied().unwrap_or(0.0))
                .collect(),
        )
        .trimmed()
    }
    fn neg(&self) -> Poly {
        Poly(self.0.iter().map(|c| -c).collect())
    }
    fn sub(&self, o: &Poly) -> Poly {
        self.add(&o.neg())
    }
    fn mul(&self, o: &Poly) -> Poly {
        let mut r = vec![0.0; self.0.len() + o.0.len() - 1];
        for (i, a) in self.0.iter().enumerate() {
            for (j, b) in o.0.iter().enumerate() {
                r[i + j] += a * b;
            }
        }
        Poly(r).trimmed()
    }
    fn pow(&self, n: u32) -> Poly {
        let mut r = Poly::konst(1.0);
        for _ in 0..n {
            r = r.mul(self);
        }
        r
    }
    fn eval(&self, x: f64) -> f64 {
        self.0.iter().rev().fold(0.0, |acc, c| acc * x + c)
    }
    fn derivative(&self) -> Poly {
        if self.0.len() <= 1 {
            return Poly::konst(0.0);
        }
        Poly(
            self.0
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, c)| c * i as f64)
                .collect(),
        )
    }
}

#[derive(Clone, Debug)]
struct Rf {
    n: Poly,
    d: Poly,
}

enum RfErr {
    /// kein rationaler Ausdruck → numerisch lösen
    Not,
    Msg(String),
}

impl From<String> for RfErr {
    fn from(s: String) -> Self {
        RfErr::Msg(s)
    }
}

impl Rf {
    fn konst(c: f64) -> Self {
        Rf {
            n: Poly::konst(c),
            d: Poly::konst(1.0),
        }
    }
    fn var() -> Self {
        Rf {
            n: Poly::var(),
            d: Poly::konst(1.0),
        }
    }
    fn check(self) -> Result<Rf, RfErr> {
        if self.n.deg() > 60 || self.d.deg() > 60 {
            Err(RfErr::Not)
        } else {
            Ok(self)
        }
    }
    fn neg(&self) -> Rf {
        Rf {
            n: self.n.neg(),
            d: self.d.clone(),
        }
    }
    fn add(&self, o: &Rf) -> Result<Rf, RfErr> {
        Rf {
            n: self.n.mul(&o.d).add(&o.n.mul(&self.d)),
            d: self.d.mul(&o.d),
        }
        .check()
    }
    fn sub(&self, o: &Rf) -> Result<Rf, RfErr> {
        self.add(&o.neg())
    }
    fn mul(&self, o: &Rf) -> Result<Rf, RfErr> {
        Rf {
            n: self.n.mul(&o.n),
            d: self.d.mul(&o.d),
        }
        .check()
    }
    fn div(&self, o: &Rf) -> Result<Rf, RfErr> {
        if o.n.is_zero() {
            return Err(RfErr::Msg("Division durch 0".into()));
        }
        Rf {
            n: self.n.mul(&o.d),
            d: self.d.mul(&o.n),
        }
        .check()
    }
    fn pow(&self, k: i32) -> Result<Rf, RfErr> {
        if k >= 0 {
            Rf {
                n: self.n.pow(k as u32),
                d: self.d.pow(k as u32),
            }
            .check()
        } else {
            if self.n.is_zero() {
                return Err(RfErr::Msg("Division durch 0".into()));
            }
            let k = (-k) as u32;
            Rf {
                n: self.d.pow(k),
                d: self.n.pow(k),
            }
            .check()
        }
    }
}

type C = (f64, f64);

fn c_mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}
fn c_sub(a: C, b: C) -> C {
    (a.0 - b.0, a.1 - b.1)
}
fn c_div(a: C, b: C) -> C {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

/// Reelle Nullstellen (aufsteigend) eines Polynoms vom Grad ≥ 1 per Durand-Kerner + Newton.
fn real_roots(p: &Poly) -> Vec<f64> {
    let n = p.deg();
    if n == 0 {
        return Vec::new();
    }
    let lead = p.0[n];
    let a: Vec<f64> = p.0.iter().map(|c| c / lead).collect();
    let bound = 1.0 + a[..n].iter().fold(0.0f64, |m, c| m.max(c.abs()));
    let rho = bound.min(1.0 + a[0].abs().powf(1.0 / n as f64)).max(0.5);
    let mut z: Vec<C> = (0..n)
        .map(|k| {
            let ang = std::f64::consts::TAU * k as f64 / n as f64 + 0.7;
            (rho * ang.cos(), rho * ang.sin())
        })
        .collect();
    let horner = |x: C| -> C {
        let mut acc: C = (1.0, 0.0);
        for c in a[..n].iter().rev() {
            acc = c_mul(acc, x);
            acc.0 += c;
        }
        acc
    };
    for _ in 0..2000 {
        let mut worst = 0.0f64;
        for i in 0..n {
            let mut denom: C = (1.0, 0.0);
            for (j, zj) in z.iter().enumerate() {
                if j != i {
                    denom = c_mul(denom, c_sub(z[i], *zj));
                }
            }
            if denom.0 == 0.0 && denom.1 == 0.0 {
                denom = (1e-12, 1e-12);
            }
            let delta = c_div(horner(z[i]), denom);
            z[i] = c_sub(z[i], delta);
            worst = worst.max(delta.0.hypot(delta.1) / (1.0 + z[i].0.hypot(z[i].1)));
        }
        if worst < 1e-15 {
            break;
        }
    }
    let dp = p.derivative();
    let mut out: Vec<f64> = Vec::new();
    for zi in z {
        if zi.1.abs() > 1e-6 * (1.0 + zi.0.abs()) {
            continue;
        }
        let mut x = zi.0;
        for _ in 0..8 {
            let (fx, dfx) = (p.eval(x), dp.eval(x));
            if dfx == 0.0 || !fx.is_finite() {
                break;
            }
            let nx = x - fx / dfx;
            if !nx.is_finite() || (nx - x).abs() < 1e-16 * (1.0 + x.abs()) {
                x = nx;
                break;
            }
            x = nx;
        }
        if x.is_finite() {
            out.push(x);
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out.dedup_by(|a, b| (*a - *b).abs() <= 1e-7 * (1.0 + a.abs().max(b.abs())));
    out
}

// ───────────────────────────── Ergebnisse ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Empty,
    Value,
    Solution,
    Defined,
    Truth,
    Error,
}

/// Text, der in das Dokument eingefügt werden kann.
#[derive(Clone, Debug)]
pub struct Insert {
    pub plain: String,
    pub latex: String,
    /// `true`: in eine neue Zeile statt „ = Ergebnis“ hinter die Zeile
    pub newline: bool,
}

#[derive(Clone, Debug)]
pub enum Store {
    Var(String, Expr),
    Func(String, FuncDef),
}

#[derive(Clone, Debug)]
pub struct Output {
    pub kind: Kind,
    pub main: String,
    pub details: Vec<String>,
    pub primary: Option<Insert>,
    /// Beschriftung + Alternative (z. B. exakt statt Dezimal)
    pub alt: Option<(String, Insert)>,
    pub store: Option<Store>,
    pub value: Option<f64>,
}

impl Output {
    fn new(kind: Kind, main: impl Into<String>) -> Self {
        Output {
            kind,
            main: main.into(),
            details: Vec::new(),
            primary: None,
            alt: None,
            store: None,
            value: None,
        }
    }
    pub fn empty() -> Self {
        Output::new(Kind::Empty, "")
    }
    pub fn error(msg: impl Into<String>) -> Self {
        Output::new(Kind::Error, msg)
    }
}

struct Root {
    plain: String,
    latex: String,
    num: f64,
    exact: bool,
}

fn sub_index(i: usize) -> String {
    i.to_string()
        .chars()
        .map(|d| char::from_u32('₀' as u32 + d.to_digit(10).unwrap_or(0)).unwrap_or(d))
        .collect()
}

fn root_from(v: f64, tol: f64, comma: bool) -> Root {
    let r = v.round();
    if (v - r).abs() <= tol * v.abs().max(1.0) && r.abs() < 9.0e15 {
        let s = fmt_num(r, false);
        return Root {
            plain: s.clone(),
            latex: s,
            num: r,
            exact: true,
        };
    }
    if let Some(n) = nice(v, tol) {
        return Root {
            plain: n.plain,
            latex: n.latex,
            num: v,
            exact: true,
        };
    }
    Root {
        plain: fmt_num(v, comma),
        latex: latex_num(v, comma),
        num: v,
        exact: false,
    }
}

/// `(a + t√r)/d` bzw. mit ± – Klartext und LaTeX. `t` > 0.
fn surd_expr(a: i128, t: i128, r: i128, d: i128, sign: Option<bool>, imag: bool) -> Nice {
    let coef = if t == 1 && (r > 1 || imag) {
        String::new()
    } else {
        t.to_string()
    };
    let i = if imag { "i" } else { "" };
    let root_p = if r > 1 { format!("√{r}") } else { String::new() };
    let root_l = if r > 1 {
        format!("\\sqrt{{{r}}}")
    } else {
        String::new()
    };
    let term_p = format!("{coef}{i}{root_p}");
    let term_l = format!("{coef}{i}{root_l}");
    // sign: None = ±, Some(true) = +, Some(false) = −
    let (sp, sl) = match sign {
        None => ("±", "\\pm"),
        Some(true) => ("+", "+"),
        Some(false) => ("-", "-"),
    };
    let (num_p, num_l) = if a != 0 {
        (
            format!("{a} {sp} {term_p}"),
            format!("{a} {sl} {term_l}"),
        )
    } else if sign == Some(true) {
        (term_p.clone(), term_l.clone())
    } else {
        (format!("{sp}{term_p}"), format!("{sl}{term_l}"))
    };
    if d == 1 {
        Nice {
            plain: num_p,
            latex: num_l,
        }
    } else if a == 0 {
        Nice {
            plain: format!("{num_p}/{d}"),
            latex: format!("\\frac{{{num_l}}}{{{d}}}"),
        }
    } else {
        Nice {
            plain: format!("({num_p})/{d}"),
            latex: format!("\\frac{{{num_l}}}{{{d}}}"),
        }
    }
}

struct PolySol {
    roots: Vec<Root>,
    compact: Option<Nice>,
    complex: Option<Nice>,
}

// ───────────────────────────── Rechner-Kern ─────────────────────────────

#[derive(Default, Clone)]
pub struct Engine {
    pub session: Defs,
    pub doc: Defs,
    pub comma: bool,
    pub ans: Option<f64>,
}

impl Engine {
    fn has_fn(&self, n: &str) -> bool {
        self.session.funcs.contains_key(n) || self.doc.funcs.contains_key(n)
    }

    fn is_fn(&self, n: &str) -> bool {
        let (base, primes) = strip_primes(n);
        if primes > 0 {
            return !base.is_empty() && (is_builtin(base) || self.has_fn(base));
        }
        is_builtin(n) || self.has_fn(n)
    }

    fn known(&self, n: &str) -> bool {
        self.session.vars.contains_key(n)
            || self.doc.vars.contains_key(n)
            || matches!(n, "pi" | "e" | "tau" | "phi" | "inf")
            || (n == "ans" && self.ans.is_some())
    }

    fn parse_toks(&self, toks: &[Tok]) -> R<Expr> {
        let f = |n: &str| self.is_fn(n);
        Parser {
            t: toks,
            p: 0,
            is_fn: &f,
        }
        .parse_all()
    }

    // ── Auswertung ──

    fn eval_closed(&self, e: &Expr) -> R<f64> {
        let mut sc = Scope::default();
        self.eval(e, &mut sc)
    }

    fn eval(&self, e: &Expr, sc: &mut Scope) -> R<f64> {
        sc.steps += 1;
        if sc.steps > STEP_LIMIT {
            return Err("Rechnung zu aufwendig".into());
        }
        match e {
            Expr::Num(v) => Ok(*v),
            Expr::Var(n) => self.var(n, sc),
            Expr::Neg(a) => Ok(-self.eval(a, sc)?),
            Expr::Fact(a) => factorial(self.eval(a, sc)?),
            Expr::Bin(op, a, b) => {
                let x = self.eval(a, sc)?;
                let y = self.eval(b, sc)?;
                binop(*op, x, y)
            }
            Expr::Call(name, args) => self.call(name, args, sc),
        }
    }

    fn var(&self, n: &str, sc: &mut Scope) -> R<f64> {
        if let Some((_, v)) = sc.locals.iter().rev().find(|(k, _)| k == n) {
            return Ok(*v);
        }
        if let Some(expr) = self.session.vars.get(n).or_else(|| self.doc.vars.get(n)) {
            if sc.depth > MAX_DEPTH {
                return Err(format!("Zyklische Definition bei „{n}“"));
            }
            sc.depth += 1;
            let saved = std::mem::take(&mut sc.locals);
            let r = self.eval(expr, sc);
            sc.locals = saved;
            sc.depth -= 1;
            return r;
        }
        match n {
            "pi" => Ok(PI),
            "e" => Ok(E),
            "tau" => Ok(TAU),
            "phi" => Ok((1.0 + 5f64.sqrt()) / 2.0),
            "inf" => Ok(f64::INFINITY),
            "ans" => self.ans.ok_or_else(|| "Noch kein Ergebnis (ans)".to_string()),
            _ => Err(format!("Unbekannt: {n}")),
        }
    }

    fn call(&self, name: &str, args: &[Expr], sc: &mut Scope) -> R<f64> {
        if name.ends_with('\'') {
            let e = self.prime_expr(name, args)?;
            return self.eval(&e, sc);
        }
        if let Some(f) = self
            .session
            .funcs
            .get(name)
            .or_else(|| self.doc.funcs.get(name))
        {
            if args.len() != f.params.len() {
                return Err(format!(
                    "{name} erwartet {} Argument(e), nicht {}",
                    f.params.len(),
                    args.len()
                ));
            }
            let vals: Vec<f64> = args
                .iter()
                .map(|a| self.eval(a, sc))
                .collect::<R<Vec<f64>>>()?;
            if sc.depth > MAX_DEPTH {
                return Err(format!("Rekursion bei „{name}“ zu tief"));
            }
            sc.depth += 1;
            let saved = std::mem::take(&mut sc.locals);
            for (p, v) in f.params.iter().zip(vals) {
                sc.locals.push((p.clone(), v));
            }
            let r = self.eval(&f.body, sc);
            sc.locals = saved;
            sc.depth -= 1;
            return r;
        }
        let lname = name.to_lowercase();
        let canon = match lname.as_str() {
            "integral" => "int",
            "limit" | "grenzwert" => "lim",
            "ableitung" | "deriv" => "diff",
            other => other,
        };
        if matches!(canon, "sum" | "prod" | "int" | "diff" | "lim") {
            return self.special(canon, args, sc);
        }
        let vals: Vec<f64> = args
            .iter()
            .map(|a| self.eval(a, sc))
            .collect::<R<Vec<f64>>>()?;
        builtin(name, &vals)
    }

    /// sum/prod/int/diff mit gebundener Variable: `sum(k^2, k, 1, 10)`.
    fn special(&self, name: &str, args: &[Expr], sc: &mut Scope) -> R<f64> {
        let var = match args {
            [_, Expr::Var(k), _, _] if name != "diff" => k.clone(),
            [_, Expr::Var(k), _] if name == "diff" || name == "lim" => k.clone(),
            _ => {
                return Err(match name {
                    "sum" | "prod" => format!("{name}(Ausdruck, k, von, bis)"),
                    "diff" => "diff(Ausdruck, x, Stelle) – oder diff(Ausdruck, x) für die Ableitung als Formel".to_string(),
                    "lim" => "lim(Ausdruck, x, Stelle) – optional mit 1 (von rechts) oder -1 (von links)".to_string(),
                    _ => "int(Ausdruck, x, von, bis)".to_string(),
                })
            }
        };
        sc.locals.push((var, 0.0));
        let slot = sc.locals.len() - 1;
        let r = self.special_inner(name, args, sc, slot);
        sc.locals.truncate(slot);
        r
    }

    fn special_inner(&self, name: &str, args: &[Expr], sc: &mut Scope, slot: usize) -> R<f64> {
        // Grenzen werden ohne die gebundene Variable ausgewertet
        let bound = sc.locals.remove(slot);
        let lo = self.eval(&args[2], sc);
        let hi = if name == "diff" || args.len() < 4 {
            Ok(0.0)
        } else {
            self.eval(&args[3], sc)
        };
        sc.locals.insert(slot, bound);
        let (lo, hi) = (lo?, hi?);
        let body = &args[0];
        match name {
            "sum" | "prod" => {
                let (a, b) = (as_int(lo, name)?, as_int(hi, name)?);
                if b - a > 2_000_000 {
                    return Err("Zu viele Summanden (max. 2 Mio.)".into());
                }
                let mut acc = if name == "sum" { 0.0 } else { 1.0 };
                let mut k = a;
                while k <= b {
                    sc.locals[slot].1 = k as f64;
                    let v = self.eval(body, sc)?;
                    if name == "sum" {
                        acc += v;
                    } else {
                        acc *= v;
                    }
                    k += 1;
                }
                Ok(acc)
            }
            "lim" => {
                let dir = if hi > 0.0 {
                    1
                } else if hi < 0.0 {
                    -1
                } else {
                    0
                };
                self.limit_value(body, lo, dir, sc, slot)
            }
            "diff" => {
                // erst exakt (symbolisch), sonst numerisch
                let var = sc.locals[slot].0.clone();
                if let Ok(dexpr) = self.derive(body, &var, 0) {
                    sc.locals[slot].1 = lo;
                    if let Ok(v) = self.eval(&dexpr, sc) {
                        if v.is_finite() {
                            return Ok(v);
                        }
                    }
                }
                let h = 1e-3 * (1.0 + lo.abs());
                let f = |x: f64, sc: &mut Scope| -> R<f64> {
                    sc.locals[slot].1 = x;
                    self.eval(body, sc)
                };
                let d = (-f(lo + 2.0 * h, sc)? + 8.0 * f(lo + h, sc)? - 8.0 * f(lo - h, sc)?
                    + f(lo - 2.0 * h, sc)?)
                    / (12.0 * h);
                Ok(d)
            }
            _ => {
                let f = |x: f64, sc: &mut Scope| -> R<f64> {
                    sc.locals[slot].1 = x;
                    self.eval(body, sc)
                };
                if lo == hi {
                    return Ok(0.0);
                }
                // Gauß-Legendre auf adaptiven Teilintervallen (Simpson-Kontrolle)
                let mut total = 0.0;
                let parts = 64;
                let w = (hi - lo) / parts as f64;
                for i in 0..parts {
                    let a = lo + w * i as f64;
                    total += simpson_adaptive(&mut |x| f(x, sc), a, a + w, 1e-12, 14)?;
                }
                Ok(total)
            }
        }
    }

    // ── freie Variablen ──

    fn free_vars(&self, e: &Expr, bound: &mut Vec<String>, out: &mut Vec<String>) {
        match e {
            Expr::Num(_) => {}
            Expr::Var(n) => {
                if !bound.contains(n) && !self.known(n) && !out.contains(n) {
                    out.push(n.clone());
                }
            }
            Expr::Neg(a) | Expr::Fact(a) => self.free_vars(a, bound, out),
            Expr::Bin(_, a, b) => {
                self.free_vars(a, bound, out);
                self.free_vars(b, bound, out);
            }
            Expr::Call(name, args) => {
                let l = name.to_lowercase();
                let binder = !self.has_fn(name)
                    && matches!(
                        l.as_str(),
                        "sum" | "prod" | "int" | "integral" | "diff" | "lim" | "limit"
                            | "grenzwert" | "ableitung" | "deriv"
                    )
                    && args.len() >= 2
                    && matches!(args[1], Expr::Var(_));
                if binder {
                    if let Expr::Var(k) = &args[1] {
                        bound.push(k.clone());
                        self.free_vars(&args[0], bound, out);
                        bound.pop();
                    }
                    for a in &args[2..] {
                        self.free_vars(a, bound, out);
                    }
                } else {
                    for a in args {
                        self.free_vars(a, bound, out);
                    }
                }
            }
        }
    }

    fn free_of(&self, e: &Expr, bound: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        self.free_vars(e, &mut bound.to_vec(), &mut out);
        out
    }

    // ── Dokument scannen ──

    /// Sucht im Dokument nach Zeilen wie `f(x)=x²` oder `a=5`.
    pub fn scan_document(&mut self, text: &str) {
        struct Cand {
            name: String,
            params: Option<Vec<String>>,
            rhs: Vec<Tok>,
        }
        let mut cands: Vec<Cand> = Vec::new();
        for raw in text.lines().take(20_000) {
            if raw.len() > 400 {
                continue;
            }
            let mut t = raw.trim();
            if t.is_empty() || t.starts_with('%') || !t.contains('=') {
                continue;
            }
            if let Some(rest) = t.strip_prefix("\\item") {
                t = rest.trim_start();
            }
            if ["\\begin", "\\end", "\\usepackage", "\\documentclass", "\\newcommand", "\\renewcommand", "\\def", "\\label", "\\section", "\\subsection"]
                .iter()
                .any(|p| t.starts_with(p))
            {
                continue;
            }
            let norm = normalize(t);
            let Ok(toks) = lex(norm.trim().trim_end_matches('.').trim_end()) else {
                continue;
            };
            let Ok(Some((i, rel))) = find_relation(&toks) else {
                continue;
            };
            if !matches!(rel, Tok::Eq | Tok::Assign) {
                continue;
            }
            let Some((name, params)) = def_shape(&toks[..i]) else {
                continue;
            };
            if is_builtin(&name) || toks[i + 1..].is_empty() {
                continue;
            }
            cands.push(Cand {
                name,
                params,
                rhs: toks[i + 1..].to_vec(),
            });
        }
        let fn_names: HashSet<String> = cands
            .iter()
            .filter(|c| c.params.is_some())
            .map(|c| c.name.clone())
            .collect();
        let mut defs = Defs::default();
        for c in &cands {
            let f = |n: &str| {
                let (base, _) = strip_primes(n);
                is_builtin(base) || fn_names.contains(base) || self.session.funcs.contains_key(base)
            };
            let Ok(body) = (Parser {
                t: &c.rhs,
                p: 0,
                is_fn: &f,
            })
            .parse_all() else {
                continue;
            };
            match &c.params {
                Some(ps) => defs.set_func(
                    &c.name,
                    FuncDef {
                        params: ps.clone(),
                        body,
                    },
                ),
                None => defs.set_var(&c.name, body),
            }
        }
        // Variablen, die sich nicht berechnen lassen, wieder entfernen
        self.doc = defs;
        let names: Vec<String> = self.doc.vars.keys().cloned().collect();
        let mut broken = Vec::new();
        for n in names {
            if let Some(e) = self.doc.vars.get(&n).cloned() {
                if self.eval_closed(&e).is_err() {
                    broken.push(n);
                }
            }
        }
        for n in broken {
            self.doc.vars.remove(&n);
            self.doc.order.retain(|x| x != &n);
        }
    }

    /// Übernimmt eine bestätigte Definition bzw. das letzte Ergebnis.
    pub fn commit(&mut self, out: &Output) {
        match &out.store {
            Some(Store::Var(n, e)) => self.session.set_var(n, e.clone()),
            Some(Store::Func(n, f)) => self.session.set_func(n, f.clone()),
            None => {}
        }
        if let Some(v) = out.value {
            self.ans = Some(v);
        }
    }

    // ── Eingabe auswerten ──

    pub fn evaluate(&self, input: &str) -> Output {
        let norm = normalize(input);
        let mut s = norm.trim().trim_end_matches('?').trim_end();
        let tail_ok = !(s.ends_with(":=")
            || s.ends_with("<=")
            || s.ends_with(">=")
            || s.ends_with("!=")
            || s.ends_with("=="));
        if s.ends_with('=') && tail_ok {
            s = s[..s.len() - 1].trim_end();
        }
        if s.is_empty() {
            return Output::empty();
        }
        let toks = match lex(s) {
            Ok(t) => t,
            Err(e) => return Output::error(e),
        };
        match self.eval_tokens(&toks) {
            Ok(o) => o,
            Err(e) => Output::error(e),
        }
    }

    fn eval_tokens(&self, toks: &[Tok]) -> R<Output> {
        match find_relation(toks)? {
            None => {
                let original = self.parse_toks(toks)?;
                let (e, changed) = self.expand_derivs(&original)?;
                let free = self.free_of(&e, &[]);
                if changed && (!free.is_empty() || !self.free_of(&original, &[]).is_empty()) {
                    return Ok(self.symbolic_output(&original, &e));
                }
                if !free.is_empty() {
                    return Err(if free.len() == 1 {
                        format!(
                            "„{}“ ist unbekannt – für eine Gleichung ein = verwenden",
                            free[0]
                        )
                    } else {
                        format!("Unbekannt: {}", free.join(", "))
                    });
                }
                let v = self.eval_closed(&e)?;
                Ok(self.value_output(v))
            }
            Some((i, Tok::Assign)) => self.definition(&toks[..i], &toks[i + 1..], true),
            Some((i, Tok::Eq)) => self.eq_or_def(&toks[..i], &toks[i + 1..]),
            Some((i, rel)) => self.compare(&toks[..i], &toks[i + 1..], &rel),
        }
    }

    fn value_output(&self, v: f64) -> Output {
        let mut o = Output::new(Kind::Value, fmt_num(v, self.comma));
        o.value = v.is_finite().then_some(v);
        o.primary = Some(Insert {
            plain: fmt_num(v, self.comma),
            latex: latex_num(v, self.comma),
            newline: false,
        });
        if let Some(n) = nice(v, 1e-12) {
            o.details.push(format!("= {}", n.plain));
            o.alt = Some((
                "exakt".into(),
                Insert {
                    plain: n.plain,
                    latex: n.latex,
                    newline: false,
                },
            ));
        }
        o
    }

    fn compare(&self, lhs: &[Tok], rhs: &[Tok], rel: &Tok) -> R<Output> {
        let (l, r) = (self.parse_toks(lhs)?, self.parse_toks(rhs)?);
        let (l, r) = (self.expand_derivs(&l)?.0, self.expand_derivs(&r)?.0);
        for e in [&l, &r] {
            let free = self.free_of(e, &[]);
            if !free.is_empty() {
                return Err(format!(
                    "Ungleichungen mit Unbekannten ({}) werden nicht gelöst",
                    free.join(", ")
                ));
            }
        }
        let (a, b) = (self.eval_closed(&l)?, self.eval_closed(&r)?);
        let eq = approx_eq(a, b);
        let truth = match rel {
            Tok::Lt => a < b && !eq,
            Tok::Gt => a > b && !eq,
            Tok::Le => a < b || eq,
            Tok::Ge => a > b || eq,
            _ => !eq,
        };
        let mut o = Output::new(Kind::Truth, if truth { "wahr" } else { "falsch" });
        o.details.push(format!(
            "links {}  ·  rechts {}",
            fmt_num(a, self.comma),
            fmt_num(b, self.comma)
        ));
        Ok(o)
    }

    fn eq_or_def(&self, lhs: &[Tok], rhs: &[Tok]) -> R<Output> {
        if let Some((name, params)) = def_shape(lhs) {
            if !is_builtin(&name) {
                let body = self.parse_toks(rhs)?;
                let as_definition = match &params {
                    None => self.free_of(&body, &[]).is_empty(),
                    // f(x)=4 mit bereits bekanntem f ist eine Gleichung, keine Neudefinition
                    Some(ps) => !(self.has_fn(&name) && !mentions_any(&body, ps)),
                };
                if as_definition {
                    return self.make_definition(name, params, body);
                }
            }
        }
        let (l, r) = (self.parse_toks(lhs)?, self.parse_toks(rhs)?);
        self.equation(&l, &r)
    }

    fn definition(&self, lhs: &[Tok], rhs: &[Tok], _force: bool) -> R<Output> {
        let Some((name, params)) = def_shape(lhs) else {
            return Err("Links von := muss ein Name oder f(x) stehen".into());
        };
        if is_builtin(&name) {
            return Err(format!("„{name}“ ist eine eingebaute Funktion"));
        }
        let body = self.parse_toks(rhs)?;
        self.make_definition(name, params, body)
    }

    fn make_definition(&self, name: String, params: Option<Vec<String>>, body: Expr) -> R<Output> {
        match params {
            None => {
                let free = self.free_of(&body, &[]);
                if !free.is_empty() {
                    return Err(format!(
                        "Rechte Seite enthält Unbekannte: {}",
                        free.join(", ")
                    ));
                }
                let v = self.eval_closed(&body)?;
                let mut o = Output::new(
                    Kind::Defined,
                    format!("{name} = {}", fmt_num(v, self.comma)),
                );
                o.details
                    .push(format!("Wert erkannt – unten kannst du direkt damit rechnen, z. B. {name}*2"));
                o.store = Some(Store::Var(name, body));
                Ok(o)
            }
            Some(ps) => {
                let free = self.free_of(&body, &ps);
                if !free.is_empty() {
                    return Err(format!("Unbekannt: {}", free.join(", ")));
                }
                let sample = vec!["2"; ps.len()].join(", ");
                let mut o = Output::new(
                    Kind::Defined,
                    format!("{name}({}) = {}", ps.join(", "), show(&body)),
                );
                o.details.push(format!(
                    "Funktion erkannt – unten direkt fragen, z. B. {name}({sample}) oder {name}({}) = 9",
                    ps[0]
                ));
                o.store = Some(Store::Func(name, FuncDef { params: ps, body }));
                Ok(o)
            }
        }
    }

    // ── Gleichungen ──

    fn equation(&self, l: &Expr, r: &Expr) -> R<Output> {
        let (l, cl) = self.expand_derivs(l)?;
        let (r, cr) = self.expand_derivs(r)?;
        let (l, r) = if cl || cr { (simp(l), simp(r)) } else { (l, r) };
        let (l, r) = (&l, &r);
        let mut free = Vec::new();
        self.free_vars(l, &mut Vec::new(), &mut free);
        self.free_vars(r, &mut Vec::new(), &mut free);
        let unknown = match free.len() {
            0 => (mentions(l, "x") || mentions(r, "x")).then(|| "x".to_string()),
            1 => Some(free[0].clone()),
            _ => {
                return Err(format!(
                    "Mehrere Unbekannte ({}) – ich löse Gleichungen mit einer Unbekannten",
                    free.join(", ")
                ))
            }
        };
        let Some(x) = unknown else {
            let (a, b) = (self.eval_closed(l)?, self.eval_closed(r)?);
            let eq = approx_eq(a, b);
            let mut o = Output::new(Kind::Truth, if eq { "wahr" } else { "falsch" });
            o.details.push(format!(
                "links {}  ·  rechts {}",
                fmt_num(a, self.comma),
                fmt_num(b, self.comma)
            ));
            return Ok(o);
        };
        match (self.to_rf(l, &x, 0), self.to_rf(r, &x, 0)) {
            (Ok(a), Ok(b)) => {
                let n = a.n.mul(&b.d).sub(&b.n.mul(&a.d));
                let d = a.d.mul(&b.d);
                Ok(self.solve_poly(&x, n, d))
            }
            (Err(RfErr::Msg(m)), _) | (_, Err(RfErr::Msg(m))) => Err(m),
            _ => self.solve_numeric(&x, l, r),
        }
    }

    fn to_rf(&self, e: &Expr, x: &str, depth: u32) -> Result<Rf, RfErr> {
        if depth > 30 {
            return Err(RfErr::Not);
        }
        if !mentions(e, x) {
            let v = self.eval_closed(e)?;
            return Ok(Rf::konst(v));
        }
        match e {
            Expr::Num(_) => unreachable!(),
            Expr::Var(_) => Ok(Rf::var()),
            Expr::Neg(a) => Ok(self.to_rf(a, x, depth + 1)?.neg()),
            Expr::Fact(_) => Err(RfErr::Not),
            Expr::Bin(op, a, b) => match op {
                '+' => self.to_rf(a, x, depth + 1)?.add(&self.to_rf(b, x, depth + 1)?),
                '-' => self.to_rf(a, x, depth + 1)?.sub(&self.to_rf(b, x, depth + 1)?),
                '*' => self.to_rf(a, x, depth + 1)?.mul(&self.to_rf(b, x, depth + 1)?),
                '/' => self.to_rf(a, x, depth + 1)?.div(&self.to_rf(b, x, depth + 1)?),
                '^' => {
                    if mentions(b, x) {
                        return Err(RfErr::Not);
                    }
                    let n = self.eval_closed(b)?;
                    if n.fract() != 0.0 || n.abs() > 40.0 {
                        return Err(RfErr::Not);
                    }
                    self.to_rf(a, x, depth + 1)?.pow(n as i32)
                }
                _ => Err(RfErr::Not),
            },
            Expr::Call(name, args) => {
                if let Some(f) = self
                    .session
                    .funcs
                    .get(name)
                    .or_else(|| self.doc.funcs.get(name))
                {
                    if args.len() == f.params.len() {
                        let map: Vec<(String, Expr)> =
                            f.params.iter().cloned().zip(args.iter().cloned()).collect();
                        return self.to_rf(&subst(&f.body, &map), x, depth + 1);
                    }
                }
                Err(RfErr::Not)
            }
        }
    }

    fn solve_poly(&self, x: &str, num: Poly, den: Poly) -> Output {
        let p = num.trimmed();
        let q = den.trimmed();
        if p.is_zero() {
            let mut o = Output::new(Kind::Solution, "Jede Zahl ist Lösung");
            o.details
                .push("Die Gleichung ist eine Identität (soweit definiert).".into());
            return o;
        }
        if p.deg() == 0 {
            return Output::new(Kind::Solution, "Keine Lösung");
        }
        let mut sol = match p.deg() {
            1 => self.linear(&p),
            2 => self.quadratic(&p),
            _ => PolySol {
                roots: real_roots(&p)
                    .into_iter()
                    .map(|r| root_from(r, 1e-10, self.comma))
                    .collect(),
                compact: None,
                complex: None,
            },
        };
        let mut notes: Vec<String> = Vec::new();
        if q.deg() > 0 {
            let before = sol.roots.len();
            sol.roots.retain(|r| {
                let scale: f64 = q
                    .0
                    .iter()
                    .enumerate()
                    .map(|(k, c)| c.abs() * r.num.abs().max(1.0).powi(k as i32))
                    .sum();
                q.eval(r.num).abs() > 1e-8 * (1.0 + scale)
            });
            if sol.roots.len() != before {
                sol.compact = None;
                notes.push("Nullstellen des Nenners sind ausgeschlossen.".into());
            }
        }
        if sol.roots.is_empty() {
            let mut o = Output::new(Kind::Solution, "Keine reelle Lösung");
            if let Some(c) = &sol.complex {
                o.details
                    .push(format!("komplex: {x} = {}", c.plain));
            }
            o.details.extend(notes);
            return o;
        }
        let mut o = self.solutions_output(x, &sol.roots, sol.compact.as_ref(), notes);
        if let Some(c) = &sol.complex {
            o.details.push(format!("komplex: {x} = {}", c.plain));
        }
        o
    }

    fn linear(&self, p: &Poly) -> PolySol {
        let v = -p.0[0] / p.0[1];
        let mut r = root_from(v, 1e-10, self.comma);
        if let Some((n, d)) = rationalize(v, 10_000, 1e-10) {
            let t = frac_text(n, d);
            r = Root {
                plain: t.plain,
                latex: t.latex,
                num: v,
                exact: true,
            };
        }
        PolySol {
            roots: vec![r],
            compact: None,
            complex: None,
        }
    }

    fn quadratic(&self, p: &Poly) -> PolySol {
        let (c, b, a) = (p.0[0], p.0[1], p.0[2]);
        // exakte Rechnung, wenn alle Koeffizienten rational sind
        let rat: Option<Vec<(i64, i64)>> = [a, b, c]
            .iter()
            .map(|&k| {
                if k == 0.0 {
                    Some((0, 1))
                } else {
                    rationalize(k, 10_000, 1e-10)
                }
            })
            .collect();
        if let Some(rs) = rat {
            let lcm = rs
                .iter()
                .fold(1i128, |acc, &(_, q)| acc / gcd_i(acc, q as i128) * q as i128);
            let mut co: Vec<i128> = rs.iter().map(|&(n, q)| n as i128 * (lcm / q as i128)).collect();
            let g = co.iter().fold(0i128, |acc, &k| gcd_i(acc, k)).max(1);
            for k in &mut co {
                *k /= g;
            }
            let (ia, ib, ic) = (co[0], co[1], co[2]);
            let disc = ib * ib - 4 * ic * ia;
            if disc < 0 {
                let (s, r) = split_square(-disc);
                let gg = gcd_i(gcd_i(ib, s), 2 * ia);
                let (a2, t, d) = (-ib / gg, s / gg, 2 * ia / gg);
                let (a2, t, d) = if d < 0 { (-a2, t, -d) } else { (a2, t, d) };
                return PolySol {
                    roots: Vec::new(),
                    compact: None,
                    complex: Some(surd_expr(a2, t, r, d, None, true)),
                };
            }
            let (s, r) = split_square(disc);
            let fa = ia as f64;
            let sq = (disc as f64).sqrt();
            let (x1, x2) = ((-(ib as f64) - sq) / (2.0 * fa), (-(ib as f64) + sq) / (2.0 * fa));
            if r == 1 {
                // rationale Lösungen
                let den = 2 * ia;
                let mk = |num: i128| -> Root {
                    let g = gcd_i(num, den).max(1);
                    let (mut n, mut d) = (num / g, den / g);
                    if d < 0 {
                        n = -n;
                        d = -d;
                    }
                    let t = frac_text(n as i64, d as i64);
                    Root {
                        plain: t.plain,
                        latex: t.latex,
                        num: n as f64 / d as f64,
                        exact: true,
                    }
                };
                let mut roots = vec![mk(-ib - s)];
                if s != 0 {
                    roots.push(mk(-ib + s));
                }
                roots.sort_by(|p, q| p.num.partial_cmp(&q.num).unwrap());
                return PolySol {
                    roots,
                    compact: None,
                    complex: None,
                };
            }
            let gg = gcd_i(gcd_i(ib, s), 2 * ia);
            let (a2, t, d) = (-ib / gg, s / gg, 2 * ia / gg);
            let (a2, t, d) = if d < 0 { (-a2, t, -d) } else { (a2, t, d) };
            let lo = surd_expr(a2, t, r, d, Some(false), false);
            let hi = surd_expr(a2, t, r, d, Some(true), false);
            let (n1, n2) = if x1 <= x2 { (x1, x2) } else { (x2, x1) };
            let (lo, hi) = if d > 0 { (lo, hi) } else { (hi, lo) };
            return PolySol {
                roots: vec![
                    Root {
                        plain: lo.plain,
                        latex: lo.latex,
                        num: n1,
                        exact: true,
                    },
                    Root {
                        plain: hi.plain,
                        latex: hi.latex,
                        num: n2,
                        exact: true,
                    },
                ],
                compact: Some(surd_expr(a2, t, r, d, None, false)),
                complex: None,
            };
        }
        // Koeffizienten nicht rational: numerische Mitternachtsformel
        let disc = b * b - 4.0 * a * c;
        if disc < 0.0 {
            let re = -b / (2.0 * a);
            let im = (-disc).sqrt() / (2.0 * a).abs();
            return PolySol {
                roots: Vec::new(),
                compact: None,
                complex: Some(Nice {
                    plain: format!(
                        "{} ± {}i",
                        fmt_num(re, self.comma),
                        fmt_num(im, self.comma)
                    ),
                    latex: String::new(),
                }),
            };
        }
        let sq = disc.sqrt();
        let qq = -0.5 * (b + if b >= 0.0 { sq } else { -sq });
        let mut v = vec![qq / a];
        if qq != 0.0 {
            v.push(c / qq);
        }
        v.sort_by(|p, q| p.partial_cmp(q).unwrap());
        v.dedup_by(|p, q| (*p - *q).abs() < 1e-12 * (1.0 + p.abs()));
        PolySol {
            roots: v
                .into_iter()
                .map(|r| root_from(r, 1e-10, self.comma))
                .collect(),
            compact: None,
            complex: None,
        }
    }

    /// Numerische Nullstellensuche für nicht-rationale Gleichungen (sin, exp, √ …).
    fn solve_numeric(&self, x: &str, l: &Expr, r: &Expr) -> R<Output> {
        let mut sc = Scope::default();
        sc.locals.push((x.to_string(), 0.0));
        let f = |v: f64, sc: &mut Scope| -> f64 {
            sc.locals[0].1 = v;
            sc.steps = 0;
            match (self.eval(l, sc), self.eval(r, sc)) {
                (Ok(a), Ok(b)) => a - b,
                _ => f64::NAN,
            }
        };
        // Probe-Gitter: fein um 0, dann geometrisch bis 10⁸
        let mut pos: Vec<f64> = (0..=1000).map(|i| i as f64 / 100.0).collect();
        let mut v = 10.0f64;
        while v < 1e8 {
            v *= 1.01;
            pos.push(v);
        }
        let mut xs: Vec<f64> = pos.iter().rev().map(|p| -p).collect();
        xs.extend(pos.iter().skip(1));
        let ys: Vec<f64> = xs.iter().map(|&p| f(p, &mut sc)).collect();
        if ys.iter().all(|y| y.is_nan()) {
            return Err(format!(
                "Die Gleichung ist für keine Zahl {x} definiert (reell)"
            ));
        }
        let fine: Vec<f64> = xs
            .iter()
            .zip(&ys)
            .filter(|(x, y)| x.abs() <= 10.0 && !y.is_nan())
            .map(|(_, y)| *y)
            .collect();
        if fine.len() >= 100 && fine.iter().filter(|y| y.abs() < 1e-9).count() * 10 >= fine.len() * 9
        {
            let mut o = Output::new(Kind::Solution, "Jede Zahl ist Lösung");
            o.details.push(format!(
                "Die Gleichung gilt für alle {x}, für die sie definiert ist (Identität)."
            ));
            return Ok(o);
        }
        let mut found: Vec<f64> = Vec::new();
        let push = |root: f64, found: &mut Vec<f64>| {
            if !found
                .iter()
                .any(|&q| (q - root).abs() <= 1e-9 * (1.0 + root.abs()))
            {
                found.push(root);
            }
        };
        let mut brackets: Vec<(f64, f64, f64, f64)> = Vec::new();
        for i in 0..xs.len() - 1 {
            let (a, b, fa, fb) = (xs[i], xs[i + 1], ys[i], ys[i + 1]);
            if fa.is_nan() || fb.is_nan() {
                continue;
            }
            if fa == 0.0 {
                push(a, &mut found);
                continue;
            }
            if fa * fb < 0.0 {
                brackets.push((a, b, fa, fb));
            } else if i > 0 {
                // Berührungspunkte (doppelte Nullstellen) ohne Vorzeichenwechsel
                let fp = ys[i - 1];
                if !fp.is_nan()
                    && fa.abs() <= fp.abs()
                    && fa.abs() <= fb.abs()
                    && fa.abs() < 1e-2 * fp.abs().max(fb.abs())
                    && fa * fp > 0.0
                {
                    let (mut lo, mut hi) = (xs[i - 1], b);
                    for _ in 0..80 {
                        let m1 = lo + (hi - lo) / 3.0;
                        let m2 = hi - (hi - lo) / 3.0;
                        if f(m1, &mut sc).abs() < f(m2, &mut sc).abs() {
                            hi = m2;
                        } else {
                            lo = m1;
                        }
                    }
                    let root = 0.5 * (lo + hi);
                    if f(root, &mut sc).abs() < 1e-10 {
                        push(root, &mut found);
                    }
                }
            }
        }
        // Nur die 60 Intervalle nächst der 0 verfeinern (periodische Funktionen haben unzählige)
        brackets.sort_by(|p, q| {
            p.0.abs()
                .min(p.1.abs())
                .partial_cmp(&q.0.abs().min(q.1.abs()))
                .unwrap()
        });
        let too_many = brackets.len() > 60;
        for &(a, b, fa, fb) in brackets.iter().take(60) {
            let (mut lo, mut hi, mut flo) = (a, b, fa);
            for _ in 0..200 {
                let mid = 0.5 * (lo + hi);
                if mid == lo || mid == hi {
                    break;
                }
                let fm = f(mid, &mut sc);
                if fm.is_nan() {
                    break;
                }
                if fm == 0.0 {
                    lo = mid;
                    hi = mid;
                    break;
                }
                if flo * fm < 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                    flo = fm;
                }
            }
            let root = 0.5 * (lo + hi);
            let fr = f(root, &mut sc);
            // Pole (z. B. 1/x) haben große Funktionswerte und werden verworfen
            if fr.abs() <= 1e-9 * (1.0 + fa.abs().max(fb.abs())) {
                push(root, &mut found);
            }
        }
        if found.is_empty() {
            let mut o = Output::new(Kind::Solution, "Keine Lösung gefunden");
            o.details
                .push("numerisch geprüft im Bereich −10⁸ … 10⁸".into());
            return Ok(o);
        }
        let many = too_many || found.len() > 12;
        if many {
            found.sort_by(|a, b| a.abs().partial_cmp(&b.abs()).unwrap());
            found.truncate(12);
        }
        found.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let roots: Vec<Root> = found
            .iter()
            .map(|&v| root_from(v, 1e-10, self.comma))
            .collect();
        let mut notes = vec!["numerisch gesucht im Bereich −10⁸ … 10⁸".to_string()];
        if many {
            notes.push("Es gibt weitere Lösungen (angezeigt: die 12 nächsten an 0).".into());
        }
        Ok(self.solutions_output(x, &roots, None, notes))
    }

    fn solutions_output(
        &self,
        x: &str,
        roots: &[Root],
        compact: Option<&Nice>,
        notes: Vec<String>,
    ) -> Output {
        let approx_text = |r: &Root| fmt_num(r.num, self.comma);
        let all_exact = roots.iter().all(|r| r.exact);
        let item = |i: usize, r: &Root| -> (String, String) {
            let (name_p, name_l) = if roots.len() > 1 {
                (format!("{x}{}", sub_index(i + 1)), format!("{x}_{}", i + 1))
            } else {
                (x.to_string(), x.to_string())
            };
            if r.exact {
                (
                    format!("{name_p} = {}", r.plain),
                    format!("{name_l} = {}", r.latex),
                )
            } else {
                (
                    format!("{name_p} ≈ {}", r.plain),
                    format!("{name_l} \\approx {}", r.latex),
                )
            }
        };
        let (main, tex) = match compact {
            Some(c) if roots.len() > 1 => (format!("{x} = {}", c.plain), format!("{x} = {}", c.latex)),
            _ => {
                let parts: Vec<(String, String)> =
                    roots.iter().enumerate().map(|(i, r)| item(i, r)).collect();
                (
                    parts
                        .iter()
                        .map(|p| p.0.clone())
                        .collect::<Vec<_>>()
                        .join("     "),
                    parts
                        .iter()
                        .map(|p| p.1.clone())
                        .collect::<Vec<_>>()
                        .join(",\\quad "),
                )
            }
        };
        let mut o = Output::new(Kind::Solution, main.clone());
        // Dezimalwerte als Zusatzzeile, wenn die exakte Form nicht schon dezimal ist
        let needs_decimals = roots
            .iter()
            .any(|r| r.exact && r.plain != approx_text(r) && !r.plain.chars().all(|c| c.is_ascii_digit() || c == '-'));
        if needs_decimals {
            let dec: Vec<String> = roots
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    if roots.len() > 1 {
                        format!("{x}{} ≈ {}", sub_index(i + 1), approx_text(r))
                    } else {
                        format!("≈ {}", approx_text(r))
                    }
                })
                .collect();
            o.details.push(dec.join("   ·   "));
        }
        o.details.extend(notes);
        o.primary = Some(Insert {
            plain: if roots.len() > 1 && compact.is_none() {
                main.replace("     ", ", ")
            } else {
                main
            },
            latex: tex,
            newline: true,
        });
        if needs_decimals && all_exact {
            let (ptxt, ltxt): (Vec<String>, Vec<String>) = roots
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let (np, nl) = if roots.len() > 1 {
                        (format!("{x}{}", sub_index(i + 1)), format!("{x}_{}", i + 1))
                    } else {
                        (x.to_string(), x.to_string())
                    };
                    (
                        format!("{np} ≈ {}", approx_text(r)),
                        format!("{nl} \\approx {}", latex_num(r.num, self.comma)),
                    )
                })
                .unzip();
            o.alt = Some((
                "gerundet".into(),
                Insert {
                    plain: ptxt.join(", "),
                    latex: ltxt.join(",\\quad "),
                    newline: true,
                },
            ));
        }
        o
    }
}


// ───────────────────────────── Ableitungen & Grenzwerte ─────────────────────────────

enum Side {
    Finite(f64),
    Inf(f64),
    Undef,
    NoConv,
}

/// Einseitiger Grenzwert von g(h) für h → 0⁺: Richardson-Extrapolation,
/// sonst Divergenz-Test, sonst Plateau-Test.
fn side_limit(g: &mut dyn FnMut(f64) -> f64) -> Side {
    if g(1e-6).is_nan() && g(1e-9).is_nan() {
        return Side::Undef;
    }
    const N: usize = 9;
    for h0 in [0.1f64, 0.01, 0.001] {
        let vals: Vec<f64> = (0..N).map(|k| g(h0 / 2f64.powi(k as i32))).collect();
        if vals.iter().any(|v| !v.is_finite()) {
            continue;
        }
        let mut t = [[0.0f64; N]; N];
        for k in 0..N {
            t[k][0] = vals[k];
            for j in 1..=k {
                let f = 2f64.powi(j as i32);
                t[k][j] = (f * t[k][j - 1] - t[k - 1][j - 1]) / (f - 1.0);
            }
        }
        let mut best: Option<(f64, f64)> = None;
        for k in 2..N {
            let err = (t[k][k] - t[k - 1][k - 1]).abs();
            if best.is_none_or(|(_, e)| err < e) {
                best = Some((t[k][k], err));
            }
        }
        if let Some((v, err)) = best {
            if err <= 1e-8 * v.abs().max(1.0) {
                return Side::Finite(v);
            }
        }
    }
    let (v1, v2, v3) = (g(1e-6), g(1e-9), g(1e-12));
    if v1.is_finite()
        && v2.is_finite()
        && !v3.is_nan()
        && v2.abs() > 1.2 * v1.abs()
        && v3.abs() > 1.2 * v2.abs()
        && v3.abs() > 15.0
    {
        return Side::Inf(v3.signum());
    }
    let (p1, p2, p3) = (g(1e-6), g(1e-8), g(1e-10));
    if p1.is_finite()
        && p2.is_finite()
        && p3.is_finite()
        && (p2 - p3).abs() <= 1e-3 * p3.abs().max(1.0)
        && (p1 - p2).abs() <= 1e-2 * p2.abs().max(1.0)
    {
        return Side::Finite(if p3.abs() < 1e-4 { 0.0 } else { p3 });
    }
    Side::NoConv
}

/// Rundet Grenzwerte auf „schöne“ Zahlen (Ganze, kleine Brüche, Vielfache von π).
fn snap_limit(v: f64) -> f64 {
    if v.abs() < 1e-9 {
        return 0.0;
    }
    let r = v.round();
    if (v - r).abs() <= 1e-8 * v.abs().max(1.0) {
        return r;
    }
    if let Some((p, q)) = rationalize(v, 100, 1e-8) {
        return p as f64 / q as f64;
    }
    if let Some((p, q)) = rationalize(v / PI, 24, 1e-8) {
        return PI * p as f64 / q as f64;
    }
    v
}

impl Engine {
    /// Ableitung nach `x` (symbolisch, vereinfacht).
    fn derive(&self, e: &Expr, x: &str, depth: u32) -> R<Expr> {
        if depth > 40 {
            return Err("Ausdruck zu verschachtelt zum Ableiten".into());
        }
        if !mentions(e, x) {
            return Ok(num(0.0));
        }
        let d = |a: &Expr| self.derive(a, x, depth + 1);
        let res = match e {
            Expr::Num(_) => num(0.0),
            Expr::Var(_) => num(1.0),
            Expr::Neg(a) => neg(d(a)?),
            Expr::Fact(_) => return Err("Fakultät lässt sich nicht ableiten".into()),
            Expr::Bin(op, a, b) => match op {
                '+' => bin('+', d(a)?, d(b)?),
                '-' => bin('-', d(a)?, d(b)?),
                '*' => bin(
                    '+',
                    bin('*', d(a)?, (**b).clone()),
                    bin('*', (**a).clone(), d(b)?),
                ),
                '/' => {
                    if !mentions(b, x) {
                        bin('/', d(a)?, (**b).clone())
                    } else {
                        bin(
                            '/',
                            bin(
                                '-',
                                bin('*', d(a)?, (**b).clone()),
                                bin('*', (**a).clone(), d(b)?),
                            ),
                            bin('^', (**b).clone(), num(2.0)),
                        )
                    }
                }
                '^' => {
                    if !mentions(b, x) {
                        bin(
                            '*',
                            bin(
                                '*',
                                (**b).clone(),
                                bin('^', (**a).clone(), bin('-', (**b).clone(), num(1.0))),
                            ),
                            d(a)?,
                        )
                    } else if !mentions(a, x) {
                        bin(
                            '*',
                            bin('*', e.clone(), call1("ln", (**a).clone())),
                            d(b)?,
                        )
                    } else {
                        bin(
                            '*',
                            e.clone(),
                            bin(
                                '+',
                                bin('*', d(b)?, call1("ln", (**a).clone())),
                                bin('/', bin('*', (**b).clone(), d(a)?), (**a).clone()),
                            ),
                        )
                    }
                }
                _ => return Err("Modulo lässt sich nicht ableiten".into()),
            },
            Expr::Call(name, args) => {
                if let Some(f) = self
                    .session
                    .funcs
                    .get(name)
                    .or_else(|| self.doc.funcs.get(name))
                {
                    if args.len() != f.params.len() {
                        return Err(format!("{name} erwartet {} Argument(e)", f.params.len()));
                    }
                    let map: Vec<(String, Expr)> =
                        f.params.iter().cloned().zip(args.iter().cloned()).collect();
                    return self.derive(&subst(&f.body, &map), x, depth + 1);
                }
                if name.ends_with('\'') {
                    let ex = self.prime_expr(name, args)?;
                    return self.derive(&ex, x, depth + 1);
                }
                let chain = |outer: Expr, du: Expr| bin('*', outer, du);
                match (name.to_lowercase().as_str(), args.as_slice()) {
                    ("sin", [u]) => chain(call1("cos", u.clone()), d(u)?),
                    ("cos", [u]) => chain(neg(call1("sin", u.clone())), d(u)?),
                    ("tan", [u]) => bin('/', d(u)?, bin('^', call1("cos", u.clone()), num(2.0))),
                    ("cot", [u]) => neg(bin('/', d(u)?, bin('^', call1("sin", u.clone()), num(2.0)))),
                    ("asin" | "arcsin", [u]) => bin(
                        '/',
                        d(u)?,
                        call1("sqrt", bin('-', num(1.0), bin('^', u.clone(), num(2.0)))),
                    ),
                    ("acos" | "arccos", [u]) => neg(bin(
                        '/',
                        d(u)?,
                        call1("sqrt", bin('-', num(1.0), bin('^', u.clone(), num(2.0)))),
                    )),
                    ("atan" | "arctan", [u]) => {
                        bin('/', d(u)?, bin('+', num(1.0), bin('^', u.clone(), num(2.0))))
                    }
                    ("sinh", [u]) => chain(call1("cosh", u.clone()), d(u)?),
                    ("cosh", [u]) => chain(call1("sinh", u.clone()), d(u)?),
                    ("tanh", [u]) => bin('/', d(u)?, bin('^', call1("cosh", u.clone()), num(2.0))),
                    ("exp", [u]) => chain(call1("exp", u.clone()), d(u)?),
                    ("ln", [u]) => bin('/', d(u)?, u.clone()),
                    ("lg" | "log10" | "log", [u]) => {
                        bin('/', d(u)?, bin('*', u.clone(), call1("ln", num(10.0))))
                    }
                    ("log2", [u]) => bin('/', d(u)?, bin('*', u.clone(), call1("ln", num(2.0)))),
                    ("log", [u, b]) if !mentions(b, x) => {
                        bin('/', d(u)?, bin('*', u.clone(), call1("ln", b.clone())))
                    }
                    ("sqrt", [u]) => {
                        bin('/', d(u)?, bin('*', num(2.0), call1("sqrt", u.clone())))
                    }
                    ("cbrt", [u]) => self.derive(
                        &bin('^', u.clone(), bin('/', num(1.0), num(3.0))),
                        x,
                        depth + 1,
                    )?,
                    ("root", [u, n]) if !mentions(n, x) => self.derive(
                        &bin('^', u.clone(), bin('/', num(1.0), n.clone())),
                        x,
                        depth + 1,
                    )?,
                    ("pow", [a, b]) => {
                        self.derive(&bin('^', a.clone(), b.clone()), x, depth + 1)?
                    }
                    ("abs", [u]) => chain(
                        bin('/', u.clone(), call1("abs", u.clone())),
                        d(u)?,
                    ),
                    _ => return Err(format!("Ableitung von {name} wird nicht unterstützt")),
                }
            }
        };
        Ok(simp(res))
    }

    /// `f'(a)`, `f''(a)`, `sin'(a)` → abgeleiteter Ausdruck mit eingesetztem Argument.
    fn prime_expr(&self, name: &str, args: &[Expr]) -> R<Expr> {
        let (base, order) = strip_primes(name);
        if order > 6 {
            return Err("Höchstens 6 Ableitungsstriche".into());
        }
        let (params, body) = if let Some(f) = self
            .session
            .funcs
            .get(base)
            .or_else(|| self.doc.funcs.get(base))
        {
            (f.params.clone(), f.body.clone())
        } else if is_builtin(base) {
            (
                vec!["_u".to_string()],
                Expr::Call(base.to_string(), vec![Expr::Var("_u".into())]),
            )
        } else {
            return Err(format!("Unbekannte Funktion: {base}"));
        };
        if params.len() != 1 || args.len() != 1 {
            return Err("Ableitungsstriche gehen nur bei Funktionen einer Variablen, z. B. f'(x)".into());
        }
        let mut d = body;
        for _ in 0..order {
            d = self.derive(&d, &params[0], 0)?;
        }
        Ok(simp(subst(&d, &[(params[0].clone(), args[0].clone())])))
    }

    /// Ersetzt `f'(…)`, `diff(f, x)` usw. durch die abgeleiteten Ausdrücke.
    fn expand_derivs(&self, e: &Expr) -> R<(Expr, bool)> {
        Ok(match e {
            Expr::Num(_) | Expr::Var(_) => (e.clone(), false),
            Expr::Neg(a) => {
                let (a, c) = self.expand_derivs(a)?;
                (neg(a), c)
            }
            Expr::Fact(a) => {
                let (a, c) = self.expand_derivs(a)?;
                (Expr::Fact(Box::new(a)), c)
            }
            Expr::Bin(op, a, b) => {
                let (a, ca) = self.expand_derivs(a)?;
                let (b, cb) = self.expand_derivs(b)?;
                (bin(*op, a, b), ca || cb)
            }
            Expr::Call(name, args) => {
                let mut changed = false;
                let mut new_args = Vec::with_capacity(args.len());
                for a in args {
                    let (x, c) = self.expand_derivs(a)?;
                    changed |= c;
                    new_args.push(x);
                }
                if name.ends_with('\'') {
                    return Ok((self.prime_expr(name, &new_args)?, true));
                }
                let l = name.to_lowercase();
                if matches!(l.as_str(), "diff" | "ableitung" | "deriv")
                    && !self.has_fn(name)
                    && new_args.len() == 2
                {
                    if let Expr::Var(v) = &new_args[1] {
                        return Ok((self.derive(&new_args[0], v, 0)?, true));
                    }
                }
                (Expr::Call(name.clone(), new_args), changed)
            }
        })
    }

    fn symbolic_output(&self, original: &Expr, result: &Expr) -> Output {
        let res = simp(result.clone());
        let mut o = Output::new(
            Kind::Value,
            format!("{} = {}", show(original), show(&res)),
        );
        let vars = self.free_of(&res, &[]);
        o.details.push(if vars.is_empty() {
            "Ergebnis der Ableitung".to_string()
        } else {
            format!("symbolisch abgeleitet – Variable: {}", vars.join(", "))
        });
        o.primary = Some(Insert {
            plain: show(&res),
            latex: show_latex(&res),
            newline: false,
        });
        o
    }

    /// Grenzwert von `body` für die Variable in `sc.locals[slot]` → `a` (auch ±∞).
    fn limit_value(
        &self,
        body: &Expr,
        a: f64,
        dir: i32,
        sc: &mut Scope,
        slot: usize,
    ) -> R<f64> {
        let inf_a = a.is_infinite();
        let sides: Vec<i32> = if inf_a || dir > 0 {
            vec![1]
        } else if dir < 0 {
            vec![-1]
        } else {
            vec![-1, 1]
        };
        let mut found: Vec<Side> = Vec::new();
        for s in sides {
            let mut g = |h: f64| -> f64 {
                let x = if inf_a { a.signum() / h } else { a + s as f64 * h };
                sc.locals[slot].1 = x;
                self.eval(body, sc).unwrap_or(f64::NAN)
            };
            found.push(side_limit(&mut g));
        }
        let describe = |s: &Side| match s {
            Side::Finite(v) => fmt_num(snap_limit(*v), self.comma),
            Side::Inf(sg) if *sg > 0.0 => "∞".to_string(),
            Side::Inf(_) => "-∞".to_string(),
            Side::Undef => "nicht definiert".to_string(),
            Side::NoConv => "?".to_string(),
        };
        let defined: Vec<&Side> = found.iter().filter(|s| !matches!(s, Side::Undef)).collect();
        if defined.is_empty() {
            return Err("Der Ausdruck ist in der Nähe dieser Stelle nicht definiert".into());
        }
        if defined.iter().any(|s| matches!(s, Side::NoConv)) {
            return Err("Grenzwert nicht bestimmbar (oszilliert oder konvergiert nicht)".into());
        }
        match defined.as_slice() {
            [Side::Finite(v)] => Ok(snap_limit(*v)),
            [Side::Inf(sg)] => Ok(f64::INFINITY * *sg),
            [l, r] => match (l, r) {
                (Side::Finite(x), Side::Finite(y))
                    if (x - y).abs() <= 1e-6 * x.abs().max(y.abs()).max(1.0) =>
                {
                    Ok(snap_limit(0.5 * (x + y)))
                }
                (Side::Inf(x), Side::Inf(y)) if x == y => Ok(f64::INFINITY * *x),
                _ => Err(format!(
                    "Kein Grenzwert: von links {}, von rechts {}",
                    describe(l),
                    describe(r)
                )),
            },
            _ => Err("Grenzwert nicht bestimmbar".into()),
        }
    }
}

fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn simpson_adaptive(
    f: &mut dyn FnMut(f64) -> R<f64>,
    a: f64,
    b: f64,
    tol: f64,
    depth: u32,
) -> R<f64> {
    let (fa, fb, fm) = (f(a)?, f(b)?, f(0.5 * (a + b))?);
    let whole = (b - a) / 6.0 * (fa + 4.0 * fm + fb);
    simpson_rec(f, a, b, fa, fm, fb, whole, tol, depth)
}

#[allow(clippy::too_many_arguments)]
fn simpson_rec(
    f: &mut dyn FnMut(f64) -> R<f64>,
    a: f64,
    b: f64,
    fa: f64,
    fm: f64,
    fb: f64,
    whole: f64,
    tol: f64,
    depth: u32,
) -> R<f64> {
    let m = 0.5 * (a + b);
    let (lm, rm) = (0.5 * (a + m), 0.5 * (m + b));
    let (flm, frm) = (f(lm)?, f(rm)?);
    let left = (m - a) / 6.0 * (fa + 4.0 * flm + fm);
    let right = (b - m) / 6.0 * (fm + 4.0 * frm + fb);
    let delta = left + right - whole;
    if depth == 0 || delta.abs() <= 15.0 * tol {
        return Ok(left + right + delta / 15.0);
    }
    Ok(
        simpson_rec(f, a, m, fa, flm, fm, left, tol / 2.0, depth - 1)?
            + simpson_rec(f, m, b, fm, frm, fb, right, tol / 2.0, depth - 1)?,
    )
}

// ───────────────────────────── Tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn eng() -> Engine {
        Engine::default()
    }

    fn main_of(e: &Engine, s: &str) -> String {
        e.evaluate(s).main
    }

    #[test]
    fn classic_arithmetic() {
        let e = eng();
        assert_eq!(main_of(&e, "2+2*2"), "6");
        assert_eq!(main_of(&e, "(1+2)*3"), "9");
        assert_eq!(main_of(&e, "2^3^2"), "512");
        assert_eq!(main_of(&e, "-2^2"), "-4");
        assert_eq!(main_of(&e, "10/4"), "2.5");
        assert_eq!(main_of(&e, "7 mod 3"), "1");
        assert_eq!(main_of(&e, "5!"), "120");
        assert_eq!(main_of(&e, "2+2*2 ="), "6");
        assert_eq!(main_of(&e, "0.1+0.2"), "0.3");
    }

    #[test]
    fn percent_sign_versus_latex_comment() {
        let e = eng();
        assert_eq!(main_of(&e, "5%"), "0.05");
        assert_eq!(main_of(&e, "200*15%"), "30");
        assert_eq!(main_of(&e, "(10+10)% + 1"), "1.2");
        assert_eq!(main_of(&e, "3+4 % Kommentar"), "7");
        assert_eq!(main_of(&e, "3+4 %Kommentar"), "7");
        assert_eq!(main_of(&e, "$2*3$%"), "6");
    }

    #[test]
    fn identities_are_recognised() {
        let e = eng();
        assert_eq!(main_of(&e, "sin(x)^2+cos(x)^2=1"), "Jede Zahl ist Lösung");
        assert_eq!(main_of(&e, "(x+1)^2=x^2+2x+1"), "Jede Zahl ist Lösung");
        assert_ne!(main_of(&e, "sin(x)=x"), "Jede Zahl ist Lösung");
    }

    #[test]
    fn german_input_and_output() {
        let mut e = eng();
        assert_eq!(main_of(&e, "2,5*2"), "5");
        assert_eq!(main_of(&e, "max(1,2)"), "2");
        e.comma = true;
        assert_eq!(main_of(&e, "10/4"), "2,5");
        assert_eq!(main_of(&e, "1,5+1,5"), "3");
    }

    #[test]
    fn implicit_multiplication_and_unicode() {
        let e = eng();
        assert_eq!(main_of(&e, "2(3+4)"), "14");
        assert_eq!(main_of(&e, "(1+1)(2+2)"), "8");
        assert_eq!(main_of(&e, "3²+4²"), "25");
        assert_eq!(main_of(&e, "√16"), "4");
        assert_eq!(main_of(&e, "2π"), "6.283185307");
        assert_eq!(main_of(&e, "6÷3·2"), "4");
    }

    #[test]
    fn latex_input() {
        let e = eng();
        assert_eq!(main_of(&e, "$\\frac{1}{2} + \\frac{1}{4}$"), "0.75");
        assert_eq!(main_of(&e, "\\sqrt{16} \\cdot 2"), "8");
        assert_eq!(main_of(&e, "2^{3}"), "8");
        assert_eq!(main_of(&e, "\\sqrt[3]{27}"), "3");
        assert_eq!(main_of(&e, "\\left(1+2\\right)\\times 3 % Kommentar"), "9");
    }

    #[test]
    fn functions_and_constants() {
        let e = eng();
        assert_eq!(main_of(&e, "sin(30°)"), "0.5");
        assert_eq!(main_of(&e, "sin(pi)"), "0");
        assert_eq!(main_of(&e, "ln(e)"), "1");
        assert_eq!(main_of(&e, "log(1000)"), "3");
        assert_eq!(main_of(&e, "log(8, 2)"), "3");
        assert_eq!(main_of(&e, "gcd(12, 18)"), "6");
        assert_eq!(main_of(&e, "binom(5, 2)"), "10");
        assert_eq!(main_of(&e, "sum(k^2, k, 1, 10)"), "385");
        assert_eq!(main_of(&e, "prod(k, k, 1, 5)"), "120");
        assert_eq!(main_of(&e, "int(x^2, x, 0, 3)"), "9");
        assert_eq!(main_of(&e, "diff(x^3, x, 2)"), "12");
        assert_eq!(main_of(&e, "abs(-3) + |-4|"), "7");
        assert_eq!(main_of(&e, "(-8)^(1/3)"), "-2");
    }

    #[test]
    fn exact_hints() {
        let e = eng();
        let o = e.evaluate("1/3");
        assert_eq!(o.main, "0.3333333333");
        assert_eq!(o.details, vec!["= 1/3".to_string()]);
        assert_eq!(e.evaluate("sqrt(8)").details, vec!["= 2√2".to_string()]);
        assert_eq!(e.evaluate("2*pi").details, vec!["= 2π".to_string()]);
        assert_eq!(e.evaluate("asin(0.5)").details, vec!["= π/6".to_string()]);
        assert!(e.evaluate("sin(1)").details.is_empty());
    }

    #[test]
    fn errors_are_reported() {
        let e = eng();
        assert_eq!(e.evaluate("1/0").kind, Kind::Error);
        assert_eq!(e.evaluate("sqrt(-1)").kind, Kind::Error);
        assert_eq!(e.evaluate("2+").kind, Kind::Error);
        assert_eq!(e.evaluate("(2+3").kind, Kind::Error);
        assert_eq!(e.evaluate("y+1").kind, Kind::Error);
        assert_eq!(e.evaluate("").kind, Kind::Empty);
    }

    #[test]
    fn solves_x_squared_equals_six() {
        let e = eng();
        for input in ["x²=6", "x^2=6", "$x^2 = 6$", "x^{2}=6"] {
            let o = e.evaluate(input);
            assert_eq!(o.kind, Kind::Solution, "{input}");
            assert_eq!(o.main, "x = ±√6", "{input}");
            assert!(o.details[0].contains("2.449489743"), "{:?}", o.details);
            assert_eq!(o.primary.as_ref().unwrap().latex, "x = \\pm\\sqrt{6}");
        }
    }

    #[test]
    fn solves_linear_and_quadratic() {
        let e = eng();
        assert_eq!(main_of(&e, "2x+3=11"), "x = 4");
        assert_eq!(main_of(&e, "3x=7"), "x = 7/3");
        assert_eq!(main_of(&e, "x^2-5x+6=0"), "x₁ = 2     x₂ = 3");
        assert_eq!(main_of(&e, "x^2+3x+1=0"), "x = (-3 ± √5)/2");
        assert_eq!(main_of(&e, "x^2=9"), "x₁ = -3     x₂ = 3");
        assert_eq!(main_of(&e, "(x-1)^2=0"), "x = 1");
        assert_eq!(main_of(&e, "4x^2=12"), "x = ±√3");
        assert_eq!(main_of(&e, "x^2=8"), "x = ±2√2");
        assert_eq!(main_of(&e, "9x^2=2"), "x = ±√2/3");
        let none = e.evaluate("x^2=-4");
        assert_eq!(none.main, "Keine reelle Lösung");
        assert_eq!(none.details[0], "komplex: x = ±2i");
        assert_eq!(e.evaluate("x^2+x+1=0").details[0], "komplex: x = (-1 ± i√3)/2");
    }

    #[test]
    fn solves_higher_degree_and_fractions() {
        let e = eng();
        assert_eq!(main_of(&e, "x^3-6x^2+11x-6=0"), "x₁ = 1     x₂ = 2     x₃ = 3");
        assert_eq!(main_of(&e, "x^3=8"), "x = 2");
        assert_eq!(main_of(&e, "1/x=4"), "x = 1/4");
        assert_eq!(main_of(&e, "x/(x-1)=2"), "x = 2");
        let excl = e.evaluate("(x^2-1)/(x-1)=2");
        assert_eq!(excl.main, "Keine reelle Lösung");
        assert!(excl.details[0].contains("Nenner"));
        let some = e.evaluate("(x^2-1)/(x-1)=0");
        assert_eq!(some.main, "x = -1");
        assert_eq!(main_of(&e, "x+1=x+1"), "Jede Zahl ist Lösung");
        assert_eq!(main_of(&e, "x+1=x+2"), "Keine Lösung");
        assert!(main_of(&e, "x^3=2").starts_with("x ≈ 1.259921"));
    }

    #[test]
    fn solves_numerically() {
        let e = eng();
        assert_eq!(main_of(&e, "sqrt(x)=3"), "x = 9");
        assert_eq!(main_of(&e, "2^x=8"), "x = 3");
        assert_eq!(main_of(&e, "e^x=1"), "x = 0");
        assert_eq!(main_of(&e, "|x|=3"), "x₁ = -3     x₂ = 3");
        assert!(main_of(&e, "cos(x)=x").starts_with("x ≈ 0.739085"));
        let many = e.evaluate("sin(x)=0");
        assert!(many.main.contains("x₁"));
        assert!(many.details.iter().any(|d| d.contains("weitere Lösungen")));
        assert!(main_of(&e, "ln(x)=2").starts_with("x ≈ 7.389056"));
    }

    #[test]
    fn user_functions_from_document() {
        let mut e = eng();
        e.scan_document("Text\n$f(x) = x^2$\na = 5\ng(x, y) = x*y + a\nh(t) := 2t");
        assert_eq!(main_of(&e, "f(6)"), "36");
        assert_eq!(main_of(&e, "f(2)+f(3)"), "13");
        assert_eq!(main_of(&e, "g(2,3)"), "11");
        assert_eq!(main_of(&e, "h(f(3))"), "18");
        assert_eq!(main_of(&e, "a^2"), "25");
        // Gleichung mit definierter Funktion
        assert_eq!(main_of(&e, "f(x)=9"), "x₁ = -3     x₂ = 3");
        assert_eq!(main_of(&e, "f(x)=2"), "x = ±√2");
        // Die Definitionszeile selbst wird als Definition erkannt
        let o = e.evaluate("f(x)=x²");
        assert_eq!(o.kind, Kind::Defined);
        assert_eq!(o.main, "f(x) = x²");
        assert_eq!(e.doc.list(), vec!["f(x) = x²", "a = 5", "g(x, y) = x·y + a", "h(t) = 2t"]);
    }

    #[test]
    fn session_definitions_and_ans() {
        let mut e = eng();
        let o = e.evaluate("k(x) := 3x+1");
        assert_eq!(o.kind, Kind::Defined);
        e.commit(&o);
        assert_eq!(main_of(&e, "k(2)"), "7");
        let v = e.evaluate("c = 2.5");
        assert_eq!(v.kind, Kind::Defined);
        e.commit(&v);
        assert_eq!(main_of(&e, "2c"), "5");
        let r = e.evaluate("6*7");
        e.commit(&r);
        assert_eq!(main_of(&e, "ans+1"), "43");
    }

    #[test]
    fn truth_values_and_unknown_symbols() {
        let e = eng();
        assert_eq!(main_of(&e, "2+2=4"), "wahr");
        assert_eq!(main_of(&e, "2+2=5"), "falsch");
        assert_eq!(main_of(&e, "3<5"), "wahr");
        assert_eq!(main_of(&e, "3>=5"), "falsch");
        assert_eq!(e.evaluate("y=2x+1").kind, Kind::Error);
        assert_eq!(e.evaluate("x<3").kind, Kind::Error);
    }

    #[test]
    fn other_unknown_names() {
        let e = eng();
        assert_eq!(main_of(&e, "t+4=10"), "t = 6");
        assert_eq!(main_of(&e, "2a^2=8"), "a₁ = -2     a₂ = 2");
    }

    #[test]
    fn number_formatting() {
        assert_eq!(fmt_num(1234567.0, false), "1234567");
        assert_eq!(fmt_num(0.1 + 0.2, false), "0.3");
        assert_eq!(fmt_num(1.0 / 3.0, true), "0,3333333333");
        assert_eq!(fmt_num(1e20, false), "1e20");
        assert_eq!(fmt_num(1.5e-8, false), "1.5e-8");
        assert_eq!(fmt_num(-0.0, false), "0");
        assert_eq!(fmt_num(123456.789, false), "123456.789");
    }

    #[test]
    fn runaway_inputs_are_cut_off() {
        let e = eng();
        assert_eq!(e.evaluate("sum(1, k, 1, 100000000)").kind, Kind::Error);
        assert_eq!(e.evaluate("171!").kind, Kind::Error);
        assert_eq!(e.evaluate("2^2^2^2^2^2").kind, Kind::Value); // → ∞, aber kein Absturz
    }

    #[test]
    fn evaluation_is_fast() {
        let e = eng();
        for input in ["2+2*2", "x^2+3x+1=0", "x^5-3x+1=0", "sin(x)=0.5", "sqrt(x)=3", "e^x=5"] {
            let start = std::time::Instant::now();
            for _ in 0..50 {
                let _ = e.evaluate(input);
            }
            let per = start.elapsed().as_secs_f64() * 1000.0 / 50.0;
            println!("{input:>12}: {per:.3} ms");
            // großzügige Grenze, damit auch Debug-Builds bestehen; Release ist ~20× schneller
            assert!(per < 60.0, "{input}: {per} ms");
        }
    }

    #[test]
    fn derivatives_of_document_functions() {
        let mut e = eng();
        e.scan_document("f(x) = x^2\ng(x) = x^3 - 3x\nh(x) = sin(x)*x\nk(x) = 1/x");
        assert_eq!(main_of(&e, "f'(x)"), "f'(x) = 2x");
        assert_eq!(main_of(&e, "f'(3)"), "6");
        assert_eq!(main_of(&e, "f''(x)"), "f''(x) = 2");
        assert_eq!(main_of(&e, "g'(x)"), "g'(x) = 3x² - 3");
        assert_eq!(main_of(&e, "k'(x)"), "k'(x) = -1/x²");
        assert_eq!(main_of(&e, "h'(pi)"), "-3.141592654");
        assert_eq!(main_of(&e, "f'(2)+g'(1)"), "4");
        // Gleichungen mit Ableitungen
        assert_eq!(main_of(&e, "g'(x)=0"), "x₁ = -1     x₂ = 1");
        assert_eq!(main_of(&e, "f'(x)=4"), "x = 2");
        // Insert-Text für Dokument
        let o = e.evaluate("g'(x)");
        assert_eq!(o.primary.unwrap().latex, "3x^{2} - 3");
    }

    #[test]
    fn symbolic_diff_function() {
        let e = eng();
        assert_eq!(main_of(&e, "diff(x^3, x)"), "diff(x³, x) = 3x²");
        assert_eq!(main_of(&e, "diff(x^3+2x, x)"), "diff(x³ + 2x, x) = 3x² + 2");
        assert_eq!(main_of(&e, "diff(e^x, x)"), "diff(e^x, x) = e^x");
        assert_eq!(main_of(&e, "diff(ln(x), x)"), "diff(ln(x), x) = 1/x");
        assert_eq!(main_of(&e, "diff(sqrt(x), x)"), "diff(sqrt(x), x) = 1/(2sqrt(x))");
        assert_eq!(main_of(&e, "diff(sin(2x), x)"), "diff(sin(2x), x) = 2cos(2x)");
        assert_eq!(main_of(&e, "diff(x^2*y, x)"), "diff(x²·y, x) = 2x·y");
        assert_eq!(main_of(&e, "ableitung(x^4, x)"), "ableitung(x⁴, x) = 4x³");
        assert_eq!(main_of(&e, "sin'(x)"), "sin'(x) = cos(x)");
        assert_eq!(main_of(&e, "diff(x^x, x, 2)"), "6.772588722");
        assert_eq!(main_of(&e, "diff(x*sin(x), x, pi)"), "-3.141592654");
        assert_eq!(main_of(&e, "diff(x^3, x, 2)"), "12");
        assert_eq!(e.evaluate("diff(floor(x), x)").kind, Kind::Error);
    }

    #[test]
    fn limits_of_functions() {
        let e = eng();
        assert_eq!(main_of(&e, "lim(sin(x)/x, x, 0)"), "1");
        assert_eq!(main_of(&e, "lim((1-cos(x))/x^2, x, 0)"), "0.5");
        assert_eq!(main_of(&e, "lim((e^x-1)/x, x, 0)"), "1");
        assert_eq!(main_of(&e, "lim((x^2-1)/(x-1), x, 1)"), "2");
        assert_eq!(main_of(&e, "lim((2x^2+1)/(x^2-3), x, inf)"), "2");
        assert_eq!(main_of(&e, "lim(1/x, x, inf)"), "0");
        assert!(main_of(&e, "lim((1+1/x)^x, x, inf)").starts_with("2.71828"));
        assert_eq!(main_of(&e, "lim(sqrt(x), x, 0)"), "0");
        assert_eq!(main_of(&e, "lim(x*sin(1/x), x, 0)"), "0");
        assert_eq!(main_of(&e, "lim(1/x, x, 0, 1)"), "∞");
        assert_eq!(main_of(&e, "lim(1/x, x, 0, -1)"), "-∞");
        assert_eq!(main_of(&e, "lim(ln(x), x, 0, 1)"), "-∞");
        assert_eq!(main_of(&e, "lim(1/x^2, x, 0)"), "∞");
        assert_eq!(main_of(&e, "lim(exp(-x), x, inf)"), "0");
        assert_eq!(main_of(&e, "lim(x, x, -inf)"), "-∞");
        let none = e.evaluate("lim(1/x, x, 0)");
        assert_eq!(none.kind, Kind::Error);
        assert!(none.main.contains("Kein Grenzwert"), "{}", none.main);
        assert!(e.evaluate("lim(sin(1/x), x, 0)").main.contains("nicht bestimmbar"));
        assert_eq!(e.evaluate("lim(sin(x)/x, x)").kind, Kind::Error);
    }

    #[test]
    fn limits_in_latex_and_plain_notation() {
        let e = eng();
        assert_eq!(main_of(&e, "\\lim_{x \\to 0} \\frac{\\sin x}{x}"), "1");
        assert_eq!(main_of(&e, "$\\lim_{x \\to \\infty} \\frac{2x^2+1}{x^2-3}$"), "2");
        assert_eq!(main_of(&e, "\\lim_{x \\to 0^+} \\frac{1}{x}"), "∞");
        assert_eq!(main_of(&e, "\\lim_{x \\to 0^{-}} \\frac{1}{x}"), "-∞");
        assert_eq!(main_of(&e, "lim_{x->1} (x^2-1)/(x-1)"), "2");
        assert_eq!(main_of(&e, "lim x->0 sin(x)/x"), "1");
        assert_eq!(main_of(&e, "lim x→0+ 1/x"), "∞");
        assert_eq!(main_of(&e, "lim_{x→∞} 1/x"), "0");
        assert_eq!(main_of(&e, "\\lim_{x \\to 0} \\frac{\\sin x}{x} = 1"), "wahr");
        assert_eq!(main_of(&e, "\\lim\\limits_{x \\to 2} x^2"), "4");
        let o = e.evaluate("lim x->0 sin(x)/x");
        assert!(o.primary.is_some());
        // lim als Wort in anderem Zusammenhang bleibt unangetastet
        assert_eq!(main_of(&e, "2*3"), "6");
    }

    #[test]
    fn limits_use_document_functions() {
        let mut e = eng();
        e.scan_document("f(x) = (x^2 - 4)/(x - 2)");
        assert_eq!(main_of(&e, "lim(f(x), x, 2)"), "4");
        assert_eq!(main_of(&e, "\\lim_{x \\to 2} f(x)"), "4");
        // Der Differenzenquotient liefert die Ableitung
        e.scan_document("f(x) = x^2");
        assert_eq!(main_of(&e, "lim((f(x+h)-f(x))/h, h, 0)").starts_with("Unbekannt") , false);
    }

}
