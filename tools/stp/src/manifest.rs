//! Minimal zero-dependency `patch.json` manifest & `tricore-elf-nm` symbol parser.

use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct CaveSpec {
    pub address: u32,
    pub max_size: u32,
}

#[derive(Debug, Clone)]
pub struct HookSpec {
    pub enabled: bool,
    pub address: u32,
    pub kind: String,
    pub target_symbol: Option<String>,
    pub target_address: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct PatchManifest {
    pub name: String,
    pub sw_id: String,
    pub stock: Option<String>,
    pub code_cave: Option<CaveSpec>,
    pub cal_cave: Option<CaveSpec>,
    pub hooks: Vec<HookSpec>,
}

pub fn parse_u32_auto(s: &str) -> Result<u32, String> {
    let trimmed = s.trim();
    if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        u32::from_str_radix(hex, 16).map_err(|e| format!("invalid hex '{s}': {e}"))
    } else {
        trimmed
            .parse::<u32>()
            .map_err(|e| format!("invalid integer '{s}': {e}"))
    }
}

pub fn parse_nm_symbols(path: &Path) -> Result<HashMap<String, u32>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let mut map = HashMap::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 3
            && let Ok(addr) = u32::from_str_radix(parts[0], 16)
        {
            map.insert(parts[2].to_string(), addr);
        }
    }
    Ok(map)
}

#[derive(Debug, Clone)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(HashMap<String, JsonVal>),
}

impl JsonVal {
    fn as_obj(&self) -> Option<&HashMap<String, JsonVal>> {
        match self {
            JsonVal::Obj(m) => Some(m),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(v) => Some(v),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_u32(&self) -> Result<u32, String> {
        match self {
            JsonVal::Str(s) => parse_u32_auto(s),
            JsonVal::Num(n) if *n >= 0.0 && *n <= u32::MAX as f64 => Ok(*n as u32),
            _ => Err("expected integer or hex string".into()),
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => self.expect_lit("true").map(|_| JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit("false").map(|_| JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit("null").map(|_| JsonVal::Null),
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_num(),
            other => Err(format!(
                "unexpected JSON token at {}: {:?}",
                self.pos, other
            )),
        }
    }

    fn expect_lit(&mut self, lit: &str) -> Result<(), String> {
        self.skip_ws();
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected '{lit}' at {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(format!("expected '\"' at {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return Err("unterminated JSON escape".into());
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        _ => out.push(esc as char),
                    }
                }
                c => out.push(c as char),
            }
        }
        Err("unterminated JSON string".into())
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() || matches!(b, b'-' | b'+' | b'.' | b'e' | b'E') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let n = s
            .parse::<f64>()
            .map_err(|e| format!("invalid JSON number '{s}': {e}"))?;
        Ok(JsonVal::Num(n))
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        let mut map = HashMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(map));
        }
        loop {
            let key = self.parse_str()?;
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' after key '{key}'"));
            }
            self.pos += 1;
            let val = self.parse_val()?;
            map.insert(key, val);
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(map));
                }
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
    }
}

fn parse_cave(obj: &HashMap<String, JsonVal>, key: &str) -> Result<Option<CaveSpec>, String> {
    let Some(val) = obj.get(key) else {
        return Ok(None);
    };
    let m = val
        .as_obj()
        .ok_or_else(|| format!("'{key}' must be a JSON object"))?;
    let address = m
        .get("address")
        .ok_or_else(|| format!("'{key}.address' missing"))?
        .as_u32()?;
    let max_size = m
        .get("max_size")
        .ok_or_else(|| format!("'{key}.max_size' missing"))?
        .as_u32()?;
    Ok(Some(CaveSpec { address, max_size }))
}

pub fn load_manifest(path: &Path) -> Result<PatchManifest, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let root = JsonParser::new(&src).parse_val()?;
    let obj = root
        .as_obj()
        .ok_or_else(|| "manifest root must be a JSON object".to_string())?;

    let name = obj
        .get("name")
        .and_then(JsonVal::as_str)
        .unwrap_or("unnamed_patch")
        .to_string();
    let sw_id = obj
        .get("sw_id")
        .and_then(JsonVal::as_str)
        .ok_or_else(|| {
            "manifest missing required 'sw_id' (e.g. \"SC800S50\" or \"SCGA050\")".to_string()
        })?
        .to_string();
    let stock = obj
        .get("stock")
        .and_then(JsonVal::as_str)
        .map(str::to_string);
    let code_cave = parse_cave(obj, "code_cave")?;
    let cal_cave = parse_cave(obj, "cal_cave")?;

    let mut hooks = Vec::new();
    if let Some(arr) = obj.get("hooks").and_then(JsonVal::as_arr) {
        for item in arr {
            let m = item
                .as_obj()
                .ok_or_else(|| "each hook entry must be an object".to_string())?;
            let enabled = m.get("enabled").and_then(JsonVal::as_bool).unwrap_or(true);
            let address = m
                .get("address")
                .ok_or_else(|| "hook missing 'address'".to_string())?
                .as_u32()?;
            let kind = m
                .get("kind")
                .and_then(JsonVal::as_str)
                .ok_or_else(|| "hook missing 'kind'".to_string())?
                .to_string();
            let target_symbol = m
                .get("target_symbol")
                .and_then(JsonVal::as_str)
                .map(str::to_string);
            let target_address = match m.get("target_address") {
                Some(v) => Some(v.as_u32()?),
                None => None,
            };
            hooks.push(HookSpec {
                enabled,
                address,
                kind,
                target_symbol,
                target_address,
            });
        }
    }

    Ok(PatchManifest {
        name,
        sw_id,
        stock,
        code_cave,
        cal_cave,
        hooks,
    })
}
