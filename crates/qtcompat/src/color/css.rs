//! A colour as Qt's style sheets read one: `QCss::Declaration::colorValue`
//! over `parseColorValue` (qcssparser.cpp, Qt 6.4), the path every
//! `color`, `background-color` and `border-*-color` in a style sheet takes.
//!
//! The client writes colour settings and its `Global.h` palette into style
//! sheets as text (`border-top-color: %1;`), so what Qt makes of that text,
//! not what `QColor(QString)` makes of it, is the colour on screen:
//! `rgba(r, g, b, a)` works here and not in `QColor`, `rgba(1, 2, 3)` and
//! `rgb(1, 2, 3, 4)` are invalid, an alpha of 0 to 1 is a fraction
//! (`0.5` is 127), numbers round (`1.5` is 2), `RGB(...)` is not a function Qt
//! knows, and `rgb(1/2/3)` is a colour. Checked against Qt by
//! `oracle/qtcompat` (the `css` lines of `tests/golden/qt.txt`).
//!
//! The value is read as it sits in `* { color: VALUE; }`. Not modelled:
//! `palette(role)` (needs a widget's palette; `None` here) and values holding
//! `;`, `{` or `}`, which end the declaration or the rule early in Qt.

use super::{div_257, from_string, hsl16_to_rgb16, q_round64, q_round_f32, Rgba};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok {
    S,
    Plus,
    Minus,
    Comma,
    Slash,
    Semicolon,
    Exclamation,
    String,
    Ident,
    Hash,
    Length,
    Percentage,
    Number,
    Function,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    /// Every other token Qt's scanner makes (`.`, `:`, `*`, `@x`, `~=`,
    /// an unterminated string, ...): none of them is a term or an operator.
    Other,
}

struct Symbol {
    tok: Tok,
    /// The raw text, escapes and quotes included.
    text: String,
}

impl Symbol {
    /// `Symbol::lexem()`: a backslash drops out and keeps the character after
    /// it (a backslash at the very end stays).
    fn lexem(&self) -> String {
        let chars: Vec<char> = self.text.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '\\' && i + 1 < chars.len() {
                i += 1;
            }
            out.push(chars[i]);
            i += 1;
        }
        out
    }
}

/// `Scanner::preprocess`: `\` and up to six hex digits (a seventh is left
/// alone) become that UTF-16 unit; more than `FFFF` is left as written.
fn preprocess(input: &str) -> Vec<char> {
    let mut out: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < out.len() {
        if out[i] != '\\' {
            i += 1;
            continue;
        }
        i += 1;
        let start = i;
        let mut count = 0;
        while i < out.len() && out[i].is_ascii_hexdigit() && count < 7 {
            count += 1;
            i += 1;
        }
        if count == 0 {
            continue;
        }
        let count = count.min(6);
        let digits: String = out[start..start + count].iter().collect();
        match u32::from_str_radix(&digits, 16) {
            Ok(code) if code <= 0xFFFF => {
                // A lone surrogate has no Rust char; Qt keeps the unit.
                let ch = char::from_u32(code).unwrap_or('\u{FFFD}');
                out.splice(start - 1..start + count, [ch]);
                i = start;
            }
            _ => i = start,
        }
    }
    out
}

fn is_nmstart(c: char) -> bool {
    c == '_' || c.is_ascii_alphabetic() || c as u32 >= 0x80
}

fn is_nmchar(c: char) -> bool {
    c == '_' || c == '-' || c.is_ascii_alphanumeric() || c as u32 >= 0x80
}

fn is_newline(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\x0c')
}

/// The length of an escape at `at` (`\` then a non-hex, non-newline
/// character, or `\` and one to six hex digits and one optional space).
fn escape_len(input: &[char], at: usize) -> usize {
    if input.get(at) != Some(&'\\') {
        return 0;
    }
    match input.get(at + 1) {
        None => 0,
        Some(c) if is_newline(*c) => 0,
        Some(c) if c.is_ascii_hexdigit() => {
            let mut n = 1;
            while n < 6 && input.get(at + 1 + n).is_some_and(|c| c.is_ascii_hexdigit()) {
                n += 1;
            }
            let mut len = 1 + n;
            match input.get(at + len) {
                Some('\r') if input.get(at + len + 1) == Some(&'\n') => len += 2,
                Some(' ' | '\t' | '\r' | '\n' | '\x0c') => len += 1,
                _ => {}
            }
            len
        }
        Some(_) => 2,
    }
}

/// The length of a name start (or escape) at `at`, 0 when there is none.
fn nmstart_len(input: &[char], at: usize) -> usize {
    match input.get(at) {
        Some(&c) if is_nmstart(c) => 1,
        Some('\\') => escape_len(input, at),
        _ => 0,
    }
}

fn nmchar_len(input: &[char], at: usize) -> usize {
    match input.get(at) {
        Some(&c) if is_nmchar(c) => 1,
        Some('\\') => escape_len(input, at),
        _ => 0,
    }
}

/// The length of an identifier (`-?nmstart nmchar*`) at `at`, 0 when none.
fn ident_len(input: &[char], at: usize) -> usize {
    let dash = usize::from(input.get(at) == Some(&'-'));
    let start = nmstart_len(input, at + dash);
    if start == 0 {
        return 0;
    }
    let mut len = dash + start;
    loop {
        let n = nmchar_len(input, at + len);
        if n == 0 {
            return len;
        }
        len += n;
    }
}

/// Qt's CSS scanner (the CSS 2.1 tokens it tells apart), over preprocessed text.
fn scan(input: &[char]) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut at = 0;
    let starts = |at: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(i, c)| input.get(at + i) == Some(&c))
    };
    while at < input.len() {
        let c = input[at];
        let (tok, len) = if matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c') {
            let mut n = 1;
            while input
                .get(at + n)
                .is_some_and(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | '\x0c'))
            {
                n += 1;
            }
            (Tok::S, n)
        } else if starts(at, "/*") {
            // handleCommentStart: to just past "*/", or to the last character.
            let mut pos = at + 2;
            let mut end = None;
            while pos + 1 < input.len() {
                if input[pos] == '*' && input[pos + 1] == '/' {
                    end = Some(pos + 2);
                    break;
                }
                pos += 1;
            }
            (Tok::S, end.unwrap_or(pos) - at)
        } else if starts(at, "<!--") {
            (Tok::Other, 4)
        } else if starts(at, "-->") {
            (Tok::Other, 3)
        } else if ["~=", "|=", "^=", "$=", "*="].iter().any(|s| starts(at, s)) {
            (Tok::Other, 2)
        } else if c.is_ascii_digit()
            || (c == '.' && input.get(at + 1).is_some_and(char::is_ascii_digit))
        {
            let mut n = 0;
            while input.get(at + n).is_some_and(char::is_ascii_digit) {
                n += 1;
            }
            if input.get(at + n) == Some(&'.')
                && input.get(at + n + 1).is_some_and(char::is_ascii_digit)
            {
                n += 1;
                while input.get(at + n).is_some_and(char::is_ascii_digit) {
                    n += 1;
                }
            }
            let ident = ident_len(input, at + n);
            if ident > 0 {
                (Tok::Length, n + ident)
            } else if input.get(at + n) == Some(&'%') {
                (Tok::Percentage, n + 1)
            } else {
                (Tok::Number, n)
            }
        } else if c == '#' {
            let mut n = 1;
            loop {
                let m = nmchar_len(input, at + n);
                if m == 0 {
                    break;
                }
                n += m;
            }
            (if n > 1 { Tok::Hash } else { Tok::Other }, n)
        } else if c == '@' && ident_len(input, at + 1) > 0 {
            (Tok::Other, 1 + ident_len(input, at + 1))
        } else if c == '"' || c == '\'' {
            let mut n = 1;
            let mut closed = false;
            while let Some(&d) = input.get(at + n) {
                if d == c {
                    n += 1;
                    closed = true;
                    break;
                }
                if is_newline(d) {
                    break;
                }
                if d == '\\' {
                    match input.get(at + n + 1) {
                        Some('\r') if input.get(at + n + 2) == Some(&'\n') => n += 3,
                        Some(_) => n += 2,
                        None => n += 1,
                    }
                    continue;
                }
                n += 1;
            }
            (if closed { Tok::String } else { Tok::Other }, n)
        } else if ident_len(input, at) > 0 {
            let n = ident_len(input, at);
            if input.get(at + n) == Some(&'(') {
                (Tok::Function, n + 1)
            } else {
                (Tok::Ident, n)
            }
        } else {
            let tok = match c {
                '+' => Tok::Plus,
                '-' => Tok::Minus,
                ',' => Tok::Comma,
                '/' => Tok::Slash,
                ';' => Tok::Semicolon,
                '!' => Tok::Exclamation,
                '(' => Tok::LParen,
                ')' => Tok::RParen,
                '{' => Tok::LBrace,
                '}' => Tok::RBrace,
                '[' => Tok::LBracket,
                ']' => Tok::RBracket,
                _ => Tok::Other,
            };
            (tok, 1)
        };
        let len = len.max(1).min(input.len() - at);
        out.push(Symbol {
            tok,
            text: input[at..at + len].iter().collect(),
        });
        at += len;
    }
    out
}

/// A `QCss::Value`, as far as colours need one.
#[derive(Debug, Clone)]
enum Value {
    Number(f64),
    /// The digits before `%`, still text.
    Percentage(String),
    Length,
    String(String),
    Identifier(String),
    Color(Rgba),
    Function(String, String),
    Uri,
    Operator,
}

struct Parser {
    symbols: Vec<Symbol>,
    index: usize,
}

impl Parser {
    fn new(text: &str) -> Self {
        Parser {
            symbols: scan(&preprocess(text)),
            index: 0,
        }
    }

    fn test(&mut self, tok: Tok) -> bool {
        if self.symbols.get(self.index).is_some_and(|s| s.tok == tok) {
            self.index += 1;
            true
        } else {
            false
        }
    }

    fn skip_space(&mut self) {
        while self.test(Tok::S) {}
    }

    fn lookup(&self) -> Tok {
        self.symbols[self.index - 1].tok
    }

    fn lexem(&self) -> String {
        self.symbols[self.index - 1].lexem()
    }

    fn test_term(&mut self) -> bool {
        [
            Tok::Plus,
            Tok::Minus,
            Tok::Number,
            Tok::Percentage,
            Tok::Length,
            Tok::String,
            Tok::Ident,
            Tok::Hash,
            Tok::Function,
        ]
        .into_iter()
        .any(|t| self.test(t))
    }

    /// `Parser::until(target)`, counting brackets from the token before.
    fn until(&mut self, target: Tok) -> bool {
        let (mut brace, mut brack, mut paren) = (0i32, 0i32, 0i32);
        if self.index > 0 {
            match self.symbols[self.index - 1].tok {
                Tok::LBrace => brace += 1,
                Tok::LBracket => brack += 1,
                Tok::Function | Tok::LParen => paren += 1,
                _ => {}
            }
        }
        while self.index < self.symbols.len() {
            let t = self.symbols[self.index].tok;
            self.index += 1;
            match t {
                Tok::LBrace => brace += 1,
                Tok::RBrace => brace -= 1,
                Tok::LBracket => brack += 1,
                Tok::RBracket => brack -= 1,
                Tok::Function | Tok::LParen => paren += 1,
                Tok::RParen => paren -= 1,
                _ => {}
            }
            if t == target && brace <= 0 && brack <= 0 && paren <= 0 {
                return true;
            }
            if brace < 0 || brack < 0 || paren < 0 {
                self.index -= 1;
                break;
            }
        }
        false
    }

    /// `Parser::parseTerm`, called with the term's first token taken.
    fn parse_term(&mut self) -> Option<Value> {
        let mut text = self.lexem();
        let mut unary = false;
        if matches!(self.lookup(), Tok::Plus | Tok::Minus) {
            unary = true;
            if self.index >= self.symbols.len() {
                return None;
            }
            self.index += 1;
            text += &self.lexem();
        }
        let value = match self.lookup() {
            // QVariant(QString).convert(double): QString::toDouble, 0 when unreadable.
            Tok::Number => Value::Number(text.parse().unwrap_or(0.0)),
            Tok::Percentage => {
                text.pop();
                Value::Percentage(text)
            }
            Tok::Length => Value::Length,
            Tok::String if !unary => {
                let mut chars: Vec<char> = text.chars().collect();
                chars.pop();
                chars.remove(0);
                Value::String(chars.into_iter().collect())
            }
            Tok::Ident if !unary => Value::Identifier(text),
            _ if unary => return None,
            _ => {
                self.index -= 1;
                if self.test(Tok::Hash) {
                    // parseHexColor: an invalid colour is a parse error.
                    Value::Color(from_string(&self.lexem())?)
                } else if self.test(Tok::Function) {
                    let mut name = self.lexem();
                    name.pop();
                    let mut start = self.index;
                    self.skip_space();
                    std::mem::swap(&mut start, &mut self.index);
                    if !self.until(Tok::RParen) {
                        return None;
                    }
                    let args: String = self.symbols[start..self.index - 1]
                        .iter()
                        .map(Symbol::lexem)
                        .collect();
                    self.skip_space();
                    if name == "url" {
                        Value::Uri
                    } else {
                        Value::Function(name, args)
                    }
                } else {
                    return None;
                }
            }
        };
        self.skip_space();
        Some(value)
    }

    /// `Parser::parseExpr`, after `testExpr` took the first token.
    fn parse_expr(&mut self) -> Option<Vec<Value>> {
        let mut values = vec![self.parse_term()?];
        loop {
            // parseNextOperator
            if self.index < self.symbols.len() {
                let t = self.symbols[self.index].tok;
                if matches!(t, Tok::Comma | Tok::Slash) {
                    self.index += 1;
                    self.skip_space();
                    values.push(Value::Operator);
                }
            }
            if !self.test_term() {
                return Some(values);
            }
            values.push(self.parse_term()?);
        }
    }

    /// `testPrio` and `parsePrio`: `! important`, any case.
    fn prio(&mut self) {
        let rewind = self.index;
        if !self.test(Tok::Exclamation) {
            return;
        }
        self.skip_space();
        if self.test(Tok::Ident) && self.lexem().eq_ignore_ascii_case("important") {
            self.skip_space();
        } else {
            self.index = rewind;
        }
    }
}

/// `QVariant(double).toInt()`: rounded half away from zero, then cut to 32 bits.
fn to_int(d: f64) -> i32 {
    q_round64(d) as i32
}

/// `QString::toDouble` of a percentage's digits, as `QVariant::toReal` reads them.
fn to_real(text: &str) -> f64 {
    text.parse().unwrap_or(0.0)
}

/// `QColor::toRgb()` of an HSV colour from its 16-bit components.
fn hsv16_to_rgb16(hue: u32, saturation: u32, value: u32) -> [u32; 3] {
    if saturation == 0 || hue == u16::MAX as u32 {
        return [value; 3];
    }
    let max = u16::MAX as f32;
    let h = if hue == 36000 {
        0.0f32
    } else {
        hue as f32 / 6000.0f32
    };
    let s = saturation as f32 / max;
    let v = value as f32 / max;
    let i = h as i32;
    let f = h - i as f32;
    let p = v * (1.0f32 - s);
    let r = |x: f32| q_round_f32(x * max) as u32;
    if i & 1 == 1 {
        let q = v * (1.0f32 - (s * f));
        match i {
            1 => [r(q), r(v), r(p)],
            3 => [r(p), r(q), r(v)],
            _ => [r(v), r(p), r(q)],
        }
    } else {
        let t = v * (1.0f32 - (s * (1.0f32 - f)));
        match i {
            0 => [r(v), r(t), r(p)],
            2 => [r(p), r(v), r(t)],
            _ => [r(t), r(p), r(v)],
        }
    }
}

/// `parseColorValue` for a function value: `rgb[a]`, `hsv[a]`, `hsl[a]`.
fn function_color(name: &str, args: &str) -> Option<Rgba> {
    let rgb = name.starts_with("rgb");
    let hsv = !rgb && name.starts_with("hsv");
    let hsl = !rgb && !hsv && name.starts_with("hsl");
    if !rgb && !hsv && !hsl {
        return None;
    }
    let units: Vec<u16> = name.encode_utf16().collect();
    let has_alpha = units.len() == 4 && units[3] == u16::from(b'a');
    if units.len() > 3 && !has_alpha {
        return None;
    }

    let mut p = Parser::new(args);
    if !p.test_term() {
        return None;
    }
    let digits = p.parse_expr()?;
    let count = digits.len();
    let mut numbers = [0f64; 7];
    for i in (0..count.min(7)).step_by(2) {
        numbers[i] = match &digits[i] {
            Value::Percentage(text) => {
                let max = if rgb || i != 0 { 255.0 } else { 359.0 };
                to_real(text) * (max / 100.0)
            }
            Value::Number(d) => *d,
            _ => return None,
        };
    }
    if count < 5 || (has_alpha && count != 7) || (!has_alpha && count != 5) {
        return None;
    }
    let (v1, v2, v3) = (to_int(numbers[0]), to_int(numbers[2]), to_int(numbers[4]));
    let mut alpha = 255;
    if count == 7 {
        let value = to_int(numbers[6]);
        alpha = if value <= 1 {
            (numbers[6] * 255.0) as i32
        } else {
            value
        };
    }

    let in_byte = |x: i32| (0..=255).contains(&x);
    if !in_byte(v2) || !in_byte(v3) || !in_byte(alpha) {
        return None;
    }
    if rgb {
        if !in_byte(v1) {
            return None;
        }
        return Some(Rgba::new(v1 as u8, v2 as u8, v3 as u8, alpha as u8));
    }
    // QColor::fromHsv / fromHsl: hue 0-359, or -1 for no hue.
    if !(0..360).contains(&v1) && v1 != -1 {
        return None;
    }
    let hue = if v1 == -1 {
        u16::MAX as u32
    } else {
        (v1 % 360) as u32 * 100
    };
    let (s, third) = (v2 as u32 * 0x101, v3 as u32 * 0x101);
    let c = if hsv {
        hsv16_to_rgb16(hue, s, third)
    } else {
        hsl16_to_rgb16(hue, s, third)
    };
    Some(Rgba::new(
        div_257(c[0]),
        div_257(c[1]),
        div_257(c[2]),
        alpha as u8,
    ))
}

/// The colour Qt's style sheets make of `value` in `color: VALUE;` (and the
/// other colour properties), or `None` where Qt's colour is invalid.
pub fn from_style_sheet(value: &str) -> Option<Rgba> {
    // The declaration as Qt sees it, ended by the "; }" around it.
    let mut p = Parser::new(&format!("{value}; }}"));
    p.skip_space();
    if !p.test_term() {
        return None;
    }
    let values = p.parse_expr()?;
    p.prio();
    if !p.test(Tok::Semicolon) || values.len() != 1 {
        return None;
    }
    match &values[0] {
        // QVariant(QString).convert(QColor): QColor::fromString.
        Value::Identifier(text) | Value::String(text) => from_string(text),
        Value::Color(color) => Some(*color),
        Value::Function(name, args) if !name.eq_ignore_ascii_case("palette") => {
            function_color(name, args)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // difference: qtcompat/style-sheet-palette-role-invalid
    #[test]
    fn palette_roles_are_invalid_without_a_palette() {
        assert_eq!(from_style_sheet("palette(highlight)"), None);
        assert_eq!(from_style_sheet("PALETTE(base)"), None);
    }

    #[test]
    fn qt_style_sheet_colour_rules() {
        assert_eq!(
            from_style_sheet("rgba(1,2,3,0.5)"),
            Some(Rgba::new(1, 2, 3, 127))
        );
        assert_eq!(
            from_style_sheet("rgb(1.5,2.5,3.4)"),
            Some(Rgba::opaque(2, 3, 3))
        );
        assert_eq!(from_style_sheet("rgb(1/2/3)"), Some(Rgba::opaque(1, 2, 3)));
        assert_eq!(
            from_style_sheet("hsv(359, 255, 255)"),
            Some(Rgba::opaque(255, 0, 4))
        );
        assert_eq!(
            from_style_sheet("red !important"),
            Some(Rgba::opaque(255, 0, 0))
        );
        assert_eq!(from_style_sheet("\"red\""), Some(Rgba::opaque(255, 0, 0)));
        for invalid in [
            "rgba(1,2,3)",
            "rgb(1,2,3,4)",
            "RGB(1,2,3)",
            "rgb(1 2 3)",
            "rgb(1,2,3",
            "red blue",
            "Dark Blue",
            "#zzz",
            "",
        ] {
            assert_eq!(from_style_sheet(invalid), None, "{invalid}");
        }
    }
}
