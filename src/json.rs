use openidea_plugin::text::unescape_json;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaretMoved {
    pub path: String,
    pub line: u32,
    pub col: u32,
    pub settled: bool,
}

/// Parses a `caret-moved` JSON payload: `{"path":"...","line":0,"col":0,"settled":true}`.
pub fn parse_caret_moved(data: &str) -> Option<CaretMoved> {
    let mut path: Option<String> = None;
    let mut line: Option<u32> = None;
    let mut col: u32 = 0;
    let mut settled = true;

    let mut p = Parser::new(data);
    p.skip_ws();
    if !p.consume_byte(b'{') {
        return None;
    }
    loop {
        p.skip_ws();
        if p.consume_byte(b'}') {
            break;
        }
        let key = p.parse_string()?;
        p.skip_ws();
        if !p.consume_byte(b':') {
            return None;
        }
        p.skip_ws();
        match key.as_str() {
            "path" => path = Some(p.parse_string()?),
            "line" => line = Some(p.parse_u32()?),
            "col" => col = p.parse_u32()?,
            "settled" => settled = p.parse_bool()?,
            _ => p.skip_value()?,
        }
        p.skip_ws();
        if p.consume_byte(b',') {
            continue;
        }
        if p.consume_byte(b'}') {
            break;
        }
        return None;
    }

    Some(CaretMoved {
        path: path?,
        line: line?,
        col,
        settled,
    })
}

/// Parses a single JSON string (e.g. `file-closed` payload).
pub fn parse_json_string(data: &str) -> Option<String> {
    let mut p = Parser::new(data);
    p.skip_ws();
    p.parse_string()
}

/// Parses a JSON array of strings (e.g. `settings-changed` payload).
pub fn parse_json_string_array(data: &str) -> Option<Vec<String>> {
    let mut p = Parser::new(data);
    p.skip_ws();
    if !p.consume_byte(b'[') {
        return None;
    }
    let mut out = Vec::new();
    loop {
        p.skip_ws();
        if p.consume_byte(b']') {
            break;
        }
        out.push(p.parse_string()?);
        p.skip_ws();
        if p.consume_byte(b',') {
            continue;
        }
        if p.consume_byte(b']') {
            break;
        }
        return None;
    }
    Some(out)
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n') {
            self.pos += 1;
        }
    }

    fn consume_byte(&mut self, expected: u8) -> bool {
        if self.bytes.get(self.pos) == Some(&expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if !self.consume_byte(b'"') {
            return None;
        }
        let start = self.pos;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'\\' => {
                    self.pos += 2;
                }
                b'"' => {
                    let raw = &self.src[start..self.pos];
                    self.pos += 1;
                    return Some(unescape_json(raw));
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
        None
    }

    fn parse_u32(&mut self) -> Option<u32> {
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        self.src[start..self.pos].parse().ok()
    }

    fn parse_bool(&mut self) -> Option<bool> {
        if self.src[self.pos..].starts_with("true") {
            self.pos += 4;
            Some(true)
        } else if self.src[self.pos..].starts_with("false") {
            self.pos += 5;
            Some(false)
        } else {
            None
        }
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match *self.bytes.get(self.pos)? {
            b'"' => {
                self.parse_string()?;
                Some(())
            }
            b'{' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.consume_byte(b'}') {
                        return Some(());
                    }
                    self.parse_string()?;
                    self.skip_ws();
                    if !self.consume_byte(b':') {
                        return None;
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if self.consume_byte(b',') {
                        continue;
                    }
                    if self.consume_byte(b'}') {
                        return Some(());
                    }
                    return None;
                }
            }
            b'[' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.consume_byte(b']') {
                        return Some(());
                    }
                    self.skip_value()?;
                    self.skip_ws();
                    if self.consume_byte(b',') {
                        continue;
                    }
                    if self.consume_byte(b']') {
                        return Some(());
                    }
                    return None;
                }
            }
            b't' if self.src[self.pos..].starts_with("true") => {
                self.pos += 4;
                Some(())
            }
            b'f' if self.src[self.pos..].starts_with("false") => {
                self.pos += 5;
                Some(())
            }
            b'n' if self.src[self.pos..].starts_with("null") => {
                self.pos += 4;
                Some(())
            }
            b'-' | b'0'..=b'9' => {
                while self.pos < self.bytes.len()
                    && matches!(
                        self.bytes[self.pos],
                        b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
                    )
                {
                    self.pos += 1;
                }
                Some(())
            }
            _ => None,
        }
    }
}
