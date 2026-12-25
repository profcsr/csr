use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

struct Locale {
    tag: String,
    name: String,
    aliases: Vec<String>,
    messages: BTreeMap<String, String>,
}

struct Parser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        let src = src.strip_prefix('\u{feff}').unwrap_or(src);
        Self { src: src.as_bytes(), pos: 0 }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.src.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn expect(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws();
        match self.src.get(self.pos) {
            Some(&b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            Some(&b) => Err(format!("expected {:?} at byte {}, got {:?}", expected as char, self.pos, b as char)),
            None => Err(format!("expected {:?} at EOF", expected as char)),
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let mut val = 0u16;
        for _ in 0..4 {
            let b = *self.src.get(self.pos).ok_or("unexpected EOF in \\u escape")?;
            self.pos += 1;
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return Err(format!("invalid hex digit {:?} in \\u escape", b as char)),
            };
            val = (val << 4) | u16::from(digit);
        }
        Ok(val)
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.pos < self.src.len() {
            let b = self.src[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.src.get(self.pos).ok_or("unexpected EOF after \\")?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.src.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                return Err("unpaired high surrogate in \\u escape".into());
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid low surrogate in \\u escape".into());
                            }
                            let cp = 0x10000 + (((u32::from(code) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
                            let ch = char::from_u32(cp).ok_or("invalid Unicode scalar value")?;
                            out.push(ch);
                        } else {
                            let ch = char::from_u32(u32::from(code)).ok_or("invalid Unicode scalar value")?;
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("unsupported escape \\{}", other as char)),
                }
                continue;
            }
            if b < 0x20 {
                return Err(format!("unescaped control byte 0x{b:02X} in string"));
            }
            let rest = std::str::from_utf8(&self.src[self.pos..]).map_err(|e| format!("invalid UTF-8: {e}"))?;
            let ch = rest.chars().next().unwrap();
            out.push(ch);
            self.pos += ch.len_utf8();
        }
        Err("unterminated string".into())
    }

    fn parse_string_array(&mut self) -> Result<Vec<String>, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(items);
        }
        loop {
            items.push(self.parse_string()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(items);
                }
                other => return Err(format!("expected ',' or ']' in array, got {other:?}")),
            }
        }
    }

    fn parse_messages(&mut self) -> Result<BTreeMap<String, String>, String> {
        self.expect(b'{')?;
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(map);
        }
        loop {
            let key = self.parse_string()?;
            self.expect(b':')?;
            let val = self.parse_string()?;
            if map.insert(key.clone(), val).is_some() {
                return Err(format!("duplicate message key {key:?}"));
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(map);
                }
                other => return Err(format!("expected ',' or '}}' in messages, got {other:?}")),
            }
        }
    }

    fn parse_locale(&mut self) -> Result<Locale, String> {
        self.expect(b'{')?;
        let mut tag = None;
        let mut name = None;
        let mut aliases = Vec::new();
        let mut messages = None;

        if self.peek() != Some(b'}') {
            loop {
                let field = self.parse_string()?;
                self.expect(b':')?;
                match field.as_str() {
                    "tag" => tag = Some(self.parse_string()?),
                    "name" => name = Some(self.parse_string()?),
                    "aliases" => aliases = self.parse_string_array()?,
                    "messages" => messages = Some(self.parse_messages()?),
                    other => return Err(format!("unknown top-level field {other:?}")),
                }
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => {
                        self.pos += 1;
                        break;
                    }
                    other => return Err(format!("expected ',' or '}}' at top level, got {other:?}")),
                }
            }
        } else {
            self.pos += 1;
        }
        if self.peek().is_some() {
            return Err(format!("trailing content at byte {}", self.pos));
        }

        Ok(Locale {
            tag: tag.ok_or("missing \"tag\"")?,
            name: name.ok_or("missing \"name\"")?,
            aliases,
            messages: messages.ok_or("missing \"messages\"")?,
        })
    }
}

fn main() {
    let dir = Path::new("../../locales") /* csr: native/locales (CARRY-MERGED.md) */;
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
        .collect();
    files.sort();
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    let locales: Vec<Locale> = files
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            Parser::new(&text)
                .parse_locale()
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        })
        .collect();
    let english = locales
        .iter()
        .position(|locale| locale.tag == "en")
        .expect("missing English catalog");
    // csr's own wording (`locales/csr`, the larp menu's catalogs) over the engine's.
    let csr = read_csr(&dir.join("csr"));
    let mut locales = locales;
    overlay_csr(&mut locales, english, &csr);
    let mut output = format!("const ENGLISH: usize = {english};\nconst CATALOGS: &[Catalog] = &[\n");
    for (i, locale) in locales.iter().enumerate() {
        let path = &files[i];
        assert!(
            !locale.tag.trim().is_empty() && !locale.name.trim().is_empty(),
            "{}: missing language tag or name",
            path.display()
        );
        assert!(
            !locales[..i].iter().any(|other| other.tag.eq_ignore_ascii_case(&locale.tag)),
            "{}: duplicate language tag {:?}",
            path.display(),
            locale.tag,
        );
        writeln!(
            output,
            "Catalog {{ tag: {:?}, name: {:?}, aliases: &{:?}, messages: &[",
            locale.tag, locale.name, locale.aliases
        )
        .unwrap();
        for (key, text) in &locale.messages {
            assert!(
                key.contains('.')
                    && key.split('.').all(|part| {
                        !part.is_empty()
                            && part
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    }),
                "{}: invalid message key {key:?}",
                path.display(),
            );
            assert!(
                locales[english].messages.contains_key(key),
                "{}: message key {key:?} has no English text",
                path.display(),
            );
            writeln!(output, "({key:?}, {text:?}),").unwrap();
        }
        output.push_str("]},\n");
    }
    output.push_str("];\n");
    // csr's catalogs as they are, for their own test (`i18n` tests).
    output.push_str("#[cfg(test)]\nconst CSR_CATALOGS: &[Catalog] = &[\n");
    for locale in &csr {
        writeln!(output, "Catalog {{ tag: {:?}, name: {:?}, aliases: &{:?}, messages: &[", locale.tag, locale.name, locale.aliases).unwrap();
        for (key, text) in &locale.messages {
            writeln!(output, "({key:?}, {text:?}),").unwrap();
        }
        output.push_str("]},\n");
    }
    output.push_str("];\n");
    let out = std::env::var_os("OUT_DIR").unwrap();
    std::fs::write(Path::new(&out).join("locales.rs"), output).unwrap();
}

/// csr's catalogs (`locales/csr/*.json`): the larp menu's wording in its ten languages and English.
fn read_csr(dir: &Path) -> Vec<Locale> {
    println!("cargo:rerun-if-changed={}", dir.display());
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<_> = entries.map(|entry| entry.unwrap().path()).filter(|path| path.extension().is_some_and(|e| e == "json")).collect();
    files.sort();
    files
        .iter()
        .map(|path| {
            println!("cargo:rerun-if-changed={}", path.display());
            let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            Parser::new(&text).parse_locale().unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        })
        .collect()
}

/// The `{...}` placeholders of a text.
fn placeholders(text: &str) -> std::collections::BTreeSet<&str> {
    let mut set = std::collections::BTreeSet::new();
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('{') {
        match after.split_once('}') {
            Some((token, close)) => {
                set.insert(token);
                rest = close;
            }
            None => break,
        }
    }
    set
}

/// `word` replaced by `with` where it stands as a word of its own, starting with a capital or
/// not as `word` is written (never inside another word, a variable's name or a file's).
fn rename(text: &str, word: &str, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(word) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + word.len()..].chars().next();
        let alone = |c: Option<char>| c.is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '\\'));
        out.push_str(&rest[..at]);
        out.push_str(if alone(before) && alone(after) { with } else { word });
        rest = &rest[at + word.len()..];
    }
    out.push_str(rest);
    out
}

/// One of csr's texts as the merged catalog takes it: none where it names larp's files (the
/// engine's text stands), else larp's name as csr's.
fn csr_text(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("larp.exe") || lower.contains("\\larp") {
        return None;
    }
    Some(rename(&rename(text, "Larp", "csr"), "larp", "csr"))
}

/// csr's wording over the engine's catalogs: a key both have takes csr's text where its
/// placeholders are the engine's English ones, a key only csr has is added (in English where a
/// language has no csr text for it). A key only the engine has keeps its text.
fn overlay_csr(locales: &mut [Locale], english: usize, csr: &[Locale]) {
    let Some(ours_en) = csr.iter().find(|l| l.tag == "en") else { return };
    let mut taken: Vec<String> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    for (key, text) in &ours_en.messages {
        let Some(text) = csr_text(text) else { continue };
        match locales[english].messages.get(key) {
            Some(theirs) if placeholders(theirs) == placeholders(&text) => {
                locales[english].messages.insert(key.clone(), text);
                taken.push(key.clone());
            }
            Some(_) => {}
            None => {
                locales[english].messages.insert(key.clone(), text);
                added.push(key.clone());
            }
        }
    }
    let english_now = locales[english].messages.clone();
    for (i, locale) in locales.iter_mut().enumerate() {
        if i == english {
            continue;
        }
        let ours = csr.iter().find(|l| l.tag.eq_ignore_ascii_case(&locale.tag));
        for key in taken.iter().chain(&added) {
            let base = &english_now[key];
            let mine = ours.and_then(|l| l.messages.get(key)).and_then(|t| csr_text(t)).filter(|t| placeholders(t) == placeholders(base));
            match mine {
                Some(text) => _ = locale.messages.insert(key.clone(), text),
                None if added.contains(key) => _ = locale.messages.insert(key.clone(), base.clone()),
                None => {}
            }
        }
    }
}
