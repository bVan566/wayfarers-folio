//! Reads SavedVariables files as data.
//!
//! SavedVariables are Lua source, but only ever `Name = <literal>`. This accepts
//! exactly that: tables, strings, numbers, booleans and nil. There is no
//! interpreter here, so anything else (a call, an operator, a function) is an
//! error and never runs.

use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;

/// Far deeper than any real file; keeps a hostile one from exhausting the stack.
const MAX_DEPTH: usize = 64;

#[derive(Debug, PartialEq)]
pub struct Error {
    pub offset: usize,
    pub what: &'static str,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} at byte {}", self.what, self.offset)
    }
}

type Result<T> = std::result::Result<T, Error>;

/// All top-level assignments. A table whose keys are exactly 1..n becomes an
/// array; any other table becomes an object with its keys as text. An empty
/// table is an empty object.
pub fn parse(source: &[u8]) -> Result<Map<String, Value>> {
    let mut p = Parser { s: source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source), i: 0 };
    let mut out = Map::new();
    loop {
        p.space()?;
        if p.i == p.s.len() {
            return Ok(out);
        }
        let name = p.word();
        if name.is_empty() {
            return p.fail("expected a variable name");
        }
        p.expect(b'=', "expected '='")?;
        let v = p.value(0)?;
        out.insert(name, v);
        p.space()?;
        p.take(b';');
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn fail<T>(&self, what: &'static str) -> Result<T> {
        Err(Error { offset: self.i, what })
    }

    fn peek(&self) -> u8 {
        self.s.get(self.i).copied().unwrap_or(0)
    }

    fn take(&mut self, c: u8) -> bool {
        let hit = self.i < self.s.len() && self.peek() == c;
        self.i += hit as usize;
        hit
    }

    fn expect(&mut self, c: u8, what: &'static str) -> Result<()> {
        self.space()?;
        if self.take(c) { Ok(()) } else { self.fail(what) }
    }

    /// Skips white space and comments.
    fn space(&mut self) -> Result<()> {
        loop {
            while self.peek().is_ascii_whitespace() {
                self.i += 1;
            }
            if !self.s[self.i..].starts_with(b"--") {
                return Ok(());
            }
            self.i += 2;
            if self.long_open().is_some() {
                self.long_string()?;
            } else {
                while self.i < self.s.len() && self.peek() != b'\n' {
                    self.i += 1;
                }
            }
        }
    }

    fn word(&mut self) -> String {
        let start = self.i;
        while self.peek().is_ascii_alphanumeric() || self.peek() == b'_' {
            self.i += 1;
        }
        String::from_utf8_lossy(&self.s[start..self.i]).into_owned()
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        self.space()?;
        match self.peek() {
            b'{' => self.table(depth + 1),
            b'"' | b'\'' => self.string().map(Value::String),
            b'[' if self.long_open().is_some() => self.long_string().map(Value::String),
            b'-' | b'.' | b'0'..=b'9' => self.number(),
            _ => {
                let start = self.i;
                match self.word().as_str() {
                    "true" => Ok(true.into()),
                    "false" => Ok(false.into()),
                    "nil" => Ok(Value::Null),
                    _ => Err(Error { offset: start, what: "not a plain data value" }),
                }
            }
        }
    }

    fn table(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return self.fail("tables nested too deeply");
        }
        self.i += 1;
        let mut list: BTreeMap<i64, Value> = BTreeMap::new();
        let mut named = Map::new();
        let mut next = 1;
        loop {
            self.space()?;
            if self.take(b'}') {
                break;
            }
            if self.peek() == b'[' && self.long_open().is_none() {
                self.i += 1;
                let key = self.value(depth)?;
                self.expect(b']', "expected ']'")?;
                self.expect(b'=', "expected '='")?;
                let v = self.value(depth)?;
                match &key {
                    Value::Number(n) if n.as_i64().is_some() => drop(list.insert(n.as_i64().unwrap(), v)),
                    Value::String(s) => drop(named.insert(s.clone(), v)),
                    Value::Number(_) | Value::Bool(_) => drop(named.insert(key.to_string(), v)),
                    _ => return self.fail("unusable table key"),
                }
            } else {
                let start = self.i;
                let name = if self.peek().is_ascii_digit() { String::new() } else { self.word() };
                self.space()?;
                if !name.is_empty() && self.take(b'=') {
                    let v = self.value(depth)?;
                    named.insert(name, v);
                } else {
                    self.i = start;
                    let v = self.value(depth)?;
                    list.insert(next, v);
                    next += 1;
                }
            }
            self.space()?;
            if !self.take(b',') && !self.take(b';') && self.peek() != b'}' {
                return self.fail("expected ',' or '}'");
            }
        }
        let sequence = !list.is_empty() && list.keys().copied().eq(1..=list.len() as i64);
        if named.is_empty() && sequence {
            return Ok(Value::Array(list.into_values().collect()));
        }
        named.extend(list.into_iter().map(|(k, v)| (k.to_string(), v)));
        Ok(Value::Object(named))
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.i;
        while matches!(self.peek(), b'+' | b'-' | b'.' | b'#' | b'(' | b')' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z') {
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).unwrap_or_default();
        if let Ok(n) = text.parse::<i64>() {
            return Ok(n.into());
        }
        if let Some(n) = text.strip_prefix("0x").and_then(|h| i64::from_str_radix(h, 16).ok()) {
            return Ok(n.into());
        }
        // Infinity and NaN are written as 1.#INF, -nan(ind) and similar: unknown.
        let lower = text.to_ascii_lowercase();
        if lower.contains("inf") || lower.contains("nan") || lower.contains("#ind") {
            return Ok(Value::Null);
        }
        match text.parse::<f64>() {
            Ok(n) => Ok(Number::from_f64(n).map_or(Value::Null, Value::Number)),
            Err(_) => Err(Error { offset: start, what: "not a number" }),
        }
    }

    fn string(&mut self) -> Result<String> {
        let quote = self.peek();
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let Some(&c) = self.s.get(self.i) else { return self.fail("text never ends") };
            self.i += 1;
            match c {
                c if c == quote => return Ok(String::from_utf8_lossy(&out).into_owned()),
                b'\n' => return self.fail("line break inside text"),
                b'\\' => {
                    let Some(&e) = self.s.get(self.i) else { return self.fail("text never ends") };
                    self.i += 1;
                    out.push(match e {
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        b'a' => 7,
                        b'b' => 8,
                        b'f' => 12,
                        b'v' => 11,
                        b'0'..=b'9' => {
                            let mut n = (e - b'0') as u32;
                            for _ in 0..2 {
                                if self.peek().is_ascii_digit() {
                                    n = n * 10 + (self.peek() - b'0') as u32;
                                    self.i += 1;
                                }
                            }
                            n.min(255) as u8
                        }
                        other => other, // quotes, backslash, escaped line break
                    });
                }
                c => out.push(c),
            }
        }
    }

    /// Level of a `[[` or `[==[` bracket at the cursor.
    fn long_open(&self) -> Option<usize> {
        let rest = self.s[self.i..].strip_prefix(b"[")?;
        let level = rest.iter().take_while(|c| **c == b'=').count();
        (rest.get(level) == Some(&b'[')).then_some(level)
    }

    fn long_string(&mut self) -> Result<String> {
        let level = self.long_open().unwrap_or(0);
        let close = [b"]".as_slice(), &vec![b'='; level], b"]"].concat();
        let start = self.i + level + 2;
        let Some(len) = self.s[start..].windows(close.len()).position(|w| w == close) else {
            return self.fail("text never ends");
        };
        self.i = start + len + close.len();
        let text = &self.s[start..start + len];
        Ok(String::from_utf8_lossy(text.strip_prefix(b"\n").unwrap_or(text)).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn one(text: &str) -> Result<Value> {
        parse(format!("V = {text}\n").as_bytes()).map(|mut m| m.remove("V").unwrap())
    }

    #[test]
    fn literals_become_data() {
        let v = one(r#"{ ["a"] = 1, b = -2.5, { "x", "y", }, [851] = true, ["t"] = "q\"\\\n\195\169", }"#).unwrap();
        assert_eq!(v, json!({"a": 1, "b": -2.5, "1": ["x", "y"], "851": true, "t": "q\"\\\n\u{e9}"}));
        assert_eq!(one("{ [1] = 5, [2] = 6, } -- [2]").unwrap(), json!([5, 6]));
        assert_eq!(one("{}").unwrap(), json!({}));
        assert_eq!(one("--[[ c ]] [=[a]]b]=]").unwrap(), json!("a]]b"));
        assert_eq!(one("{ -1.#IND, 1.#INF, nil, 3 }").unwrap(), json!([null, null, null, 3]));
    }

    #[test]
    fn code_is_rejected() {
        for bad in ["os.execute('x')", "function() end", "1 + 1", "{ print() }", "x", "{ f = load }", "'a' .. 'b'"] {
            assert!(one(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn truncated_files_are_errors_at_every_length() {
        let full = b"V = {\n[\"a\"] = {\n\"b\", -- [1]\n},\n[\"n\"] = 12,\n}";
        assert!(parse(full).is_ok());
        for n in 1..full.len() {
            assert!(parse(&full[..n]).is_err(), "{n}");
        }
        assert!(parse(&[b"V = ".as_slice(), &vec![b'{'; 100_000]].concat()).is_err());
    }
}
