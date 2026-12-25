//! Valida JSON antes de usar el lector de nodos para los registros numéricos.
//! Evita aceptar YAML arbitrario en el archivo que comparte System.Text.Json.
struct Cursor<'a> {
    bytes: &'a [u8],
    index: usize,
}
impl Cursor<'_> {
    fn whitespace(&mut self) {
        while self
            .bytes
            .get(self.index)
            .is_some_and(|b| b" \r\n\t".contains(b))
        {
            self.index += 1;
        }
    }
    fn take(&mut self, byte: u8) -> bool {
        self.whitespace();
        if self.bytes.get(self.index) == Some(&byte) {
            self.index += 1;
            true
        } else {
            false
        }
    }
    fn string(&mut self) -> bool {
        if !self.take(b'"') {
            return false;
        }
        while let Some(&b) = self.bytes.get(self.index) {
            self.index += 1;
            match b {
                b'"' => return true,
                0..=31 => return false,
                b'\\' => {
                    let Some(&escaped) = self.bytes.get(self.index) else {
                        return false;
                    };
                    self.index += 1;
                    if escaped == b'u' {
                        for _ in 0..4 {
                            if !self
                                .bytes
                                .get(self.index)
                                .is_some_and(u8::is_ascii_hexdigit)
                            {
                                return false;
                            }
                            self.index += 1;
                        }
                    } else if !b"\"\\/bfnrt".contains(&escaped) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        false
    }
    fn digits(&mut self) -> bool {
        let start = self.index;
        while self.bytes.get(self.index).is_some_and(u8::is_ascii_digit) {
            self.index += 1;
        }
        self.index > start
    }
    fn number(&mut self) -> bool {
        if self.bytes.get(self.index) == Some(&b'-') {
            self.index += 1;
        }
        let zero = self.bytes.get(self.index) == Some(&b'0');
        if zero {
            self.index += 1;
        }
        if !zero && !self.digits() {
            return false;
        }
        if self.bytes.get(self.index) == Some(&b'.') {
            self.index += 1;
            if !self.digits() {
                return false;
            }
        }
        if self
            .bytes
            .get(self.index)
            .is_some_and(|b| b"eE".contains(b))
        {
            self.index += 1;
            if self
                .bytes
                .get(self.index)
                .is_some_and(|b| b"+-".contains(b))
            {
                self.index += 1;
            }
            if !self.digits() {
                return false;
            }
        }
        true
    }
    fn value(&mut self, depth: usize) -> bool {
        if depth > 64 {
            return false;
        }
        self.whitespace();
        match self.bytes.get(self.index) {
            Some(b'"') => self.string(),
            Some(b'{') => {
                self.index += 1;
                if self.take(b'}') {
                    return true;
                }
                loop {
                    if !self.string() || !self.take(b':') || !self.value(depth + 1) {
                        return false;
                    }
                    if self.take(b'}') {
                        return true;
                    }
                    if !self.take(b',') {
                        return false;
                    }
                }
            }
            Some(b'[') => {
                self.index += 1;
                if self.take(b']') {
                    return true;
                }
                loop {
                    if !self.value(depth + 1) {
                        return false;
                    }
                    if self.take(b']') {
                        return true;
                    }
                    if !self.take(b',') {
                        return false;
                    }
                }
            }
            Some(b't' | b'f' | b'n') => {
                for word in [b"true".as_slice(), b"false", b"null"] {
                    if self.bytes[self.index..].starts_with(word) {
                        self.index += word.len();
                        return true;
                    }
                }
                false
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => false,
        }
    }
}
pub(super) fn valid(text: &str) -> bool {
    let mut c = Cursor {
        bytes: text.as_bytes(),
        index: 0,
    };
    let valid = c.value(0);
    c.whitespace();
    valid && c.index == c.bytes.len()
}
