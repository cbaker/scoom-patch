//! Minimal zero-dependency `patch.json` manifest & `tricore-elf-nm` symbol parser.

use std::collections::HashMap;
use std::path::Path;

use crate::caldef::{CalDataType, CalDefKind};
use crate::cave::{DEFAULT_PATCH_RAM_LENGTH, DEFAULT_PATCH_RAM_ORIGIN, validate_patch_ram};

/// Cave placement policy in `patch.<target>.json`.
///
/// Omitting `code_cave` / `cal_cave` (or setting `"auto"`, or omitting `"address"`) enables
/// automatic free-block discovery and `.stp` v2 dynamic relocation. Providing an explicit
/// `"address"` pins that cave at both link time and inject time (useful for static TunerPro XDFs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CavePolicy {
    Auto {
        min_size: Option<u32>,
        align: Option<u32>,
    },
    Pinned {
        address: u32,
        max_size: Option<u32>,
    },
}

impl Default for CavePolicy {
    fn default() -> Self {
        Self::Auto {
            min_size: None,
            align: None,
        }
    }
}

impl CavePolicy {
    pub const fn is_pinned(self) -> bool {
        matches!(self, Self::Pinned { .. })
    }

    pub const fn pinned_address(self) -> Option<u32> {
        match self {
            Self::Pinned { address, .. } => Some(address),
            Self::Auto { .. } => None,
        }
    }

    pub const fn max_size(self) -> Option<u32> {
        match self {
            Self::Pinned { max_size, .. } => max_size,
            Self::Auto { .. } => None,
        }
    }

    pub const fn align(self) -> Option<u32> {
        match self {
            Self::Auto { align, .. } => align,
            Self::Pinned { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamSpec {
    pub address: u32,
    pub max_size: u32,
}

impl Default for RamSpec {
    fn default() -> Self {
        Self {
            address: DEFAULT_PATCH_RAM_ORIGIN,
            max_size: DEFAULT_PATCH_RAM_LENGTH,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HookSpec {
    pub enabled: bool,
    pub address: u32,
    pub kind: String,
    pub target_symbol: Option<String>,
    pub target_address: Option<u32>,
    pub orig_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub enum AxisSpecManifest {
    Ref(String),
    Inline {
        symbol: Option<String>,
        /// Optional fixed TC1791 flash address (e.g. OEM stock `AXIS_PTS` data address `0xA08xxxxx`).
        address: Option<u32>,
        offset: u32,
        data_type: CalDataType,
        count: Option<u16>,
        units: String,
        equation: String,
        decimals: u8,
    },
}

#[derive(Debug, Clone)]
pub struct CalDefManifest {
    pub id: Option<String>,
    pub kind: CalDefKind,
    pub name: String,
    pub description: String,
    pub category: String,
    pub symbol: Option<String>,
    /// Optional fixed TC1791 flash address (e.g. stock OEM calibration parameter `0xA08xxxxx`).
    pub address: Option<u32>,
    pub offset: u32,
    pub data_type: CalDataType,
    pub rows: u16,
    pub cols: u16,
    pub col_major: bool,
    pub units: String,
    pub equation: String,
    pub decimals: u8,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub x_axis: Option<AxisSpecManifest>,
    pub y_axis: Option<AxisSpecManifest>,
}

#[derive(Debug, Clone)]
pub struct PatchManifest {
    pub name: String,
    pub sw_id: String,
    pub stock: Option<String>,
    pub code_cave: CavePolicy,
    pub cal_cave: CavePolicy,
    pub patch_ram: RamSpec,
    pub hooks: Vec<HookSpec>,
    pub cal_defs: Vec<CalDefManifest>,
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

pub fn parse_hex_bytes(s: &str) -> Result<Vec<u8>, String> {
    let cleaned: String = s.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let hex = cleaned
        .strip_prefix("0x")
        .or_else(|| cleaned.strip_prefix("0X"))
        .unwrap_or(&cleaned);
    if hex.is_empty() {
        return Err(format!("empty hex byte string '{s}'"));
    }
    if !hex.len().is_multiple_of(2) {
        return Err(format!("odd-length hex byte string '{s}'"));
    }
    if !hex.is_ascii() {
        return Err(format!("non-ASCII character in hex byte string '{s}'"));
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for i in (0..hex.len()).step_by(2) {
        let byte = u8::from_str_radix(&hex[i..i + 2], 16)
            .map_err(|e| format!("invalid hex byte '{}' in '{s}': {e}", &hex[i..i + 2]))?;
        out.push(byte);
    }
    Ok(out)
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
    fn as_f64(&self) -> Result<f64, String> {
        match self {
            JsonVal::Num(n) => Ok(*n),
            JsonVal::Str(s) => s
                .trim()
                .parse::<f64>()
                .map_err(|e| format!("invalid number '{s}': {e}")),
            _ => Err("expected number".into()),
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
        let mut out = Vec::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => {
                    return String::from_utf8(out)
                        .map_err(|e| format!("invalid UTF-8 in JSON string: {e}"));
                }
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return Err("unterminated JSON escape".into());
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        _ => out.push(esc),
                    }
                }
                c => out.push(c),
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

fn parse_cave_policy(obj: &HashMap<String, JsonVal>, key: &str) -> Result<CavePolicy, String> {
    let Some(val) = obj.get(key) else {
        return Ok(CavePolicy::default());
    };
    match val {
        JsonVal::Null => Ok(CavePolicy::default()),
        JsonVal::Str(s) if s.eq_ignore_ascii_case("auto") => Ok(CavePolicy::default()),
        JsonVal::Obj(m) => {
            if let Some(addr_val) = m.get("address") {
                if addr_val
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case("auto"))
                {
                    let min_size = m.get("min_size").map(JsonVal::as_u32).transpose()?;
                    let align = m.get("align").map(JsonVal::as_u32).transpose()?;
                    return Ok(CavePolicy::Auto { min_size, align });
                }
                let address = addr_val.as_u32()?;
                let max_size = m.get("max_size").map(JsonVal::as_u32).transpose()?;
                Ok(CavePolicy::Pinned { address, max_size })
            } else {
                let min_size = m.get("min_size").map(JsonVal::as_u32).transpose()?;
                let align = m.get("align").map(JsonVal::as_u32).transpose()?;
                Ok(CavePolicy::Auto { min_size, align })
            }
        }
        _ => Err(format!("'{key}' must be \"auto\", null, or a JSON object")),
    }
}

fn parse_ram_spec(obj: &HashMap<String, JsonVal>, key: &str) -> Result<RamSpec, String> {
    let Some(val) = obj.get(key) else {
        return Ok(RamSpec::default());
    };
    let m = val
        .as_obj()
        .ok_or_else(|| format!("'{key}' must be a JSON object"))?;
    let address = match m.get("address") {
        Some(v) => v.as_u32()?,
        None => DEFAULT_PATCH_RAM_ORIGIN,
    };
    let max_size = match m.get("max_size") {
        Some(v) => v.as_u32()?,
        None => DEFAULT_PATCH_RAM_LENGTH,
    };
    validate_patch_ram(address, max_size.max(1))?;
    Ok(RamSpec { address, max_size })
}

fn parse_axis_manifest(val: &JsonVal, field: &str) -> Result<AxisSpecManifest, String> {
    if let Some(ref_id) = val.as_str() {
        return Ok(AxisSpecManifest::Ref(ref_id.to_string()));
    }
    let m = val
        .as_obj()
        .ok_or_else(|| format!("'{field}' must be a string reference or JSON object"))?;
    if let Some(ref_id) = m.get("ref").and_then(JsonVal::as_str) {
        return Ok(AxisSpecManifest::Ref(ref_id.to_string()));
    }
    let symbol = m
        .get("symbol")
        .and_then(JsonVal::as_str)
        .map(str::to_string);
    let address = match m.get("address") {
        Some(v) => Some(v.as_u32()?),
        None => None,
    };
    let offset = match m.get("offset") {
        Some(v) => v.as_u32()?,
        None => 0,
    };
    let data_type = m
        .get("type")
        .and_then(JsonVal::as_str)
        .ok_or_else(|| format!("inline '{field}' missing required 'type'"))
        .and_then(CalDataType::parse)?;
    let count = match m.get("count") {
        Some(v) => {
            let n = v.as_u32()?;
            Some(u16::try_from(n).map_err(|_| format!("'{field}.count' out of u16 range"))?)
        }
        None => None,
    };
    let units = m
        .get("units")
        .and_then(JsonVal::as_str)
        .unwrap_or("")
        .to_string();
    let equation = m
        .get("equation")
        .and_then(JsonVal::as_str)
        .unwrap_or("X")
        .to_string();
    let decimals = match m.get("decimals") {
        Some(v) => {
            u8::try_from(v.as_u32()?).map_err(|_| format!("'{field}.decimals' out of u8 range"))?
        }
        None => {
            if equation == "X" {
                0
            } else {
                2
            }
        }
    };
    Ok(AxisSpecManifest::Inline {
        symbol,
        address,
        offset,
        data_type,
        count,
        units,
        equation,
        decimals,
    })
}

fn parse_cal_defs(obj: &HashMap<String, JsonVal>) -> Result<Vec<CalDefManifest>, String> {
    let Some(val) = obj.get("cal_defs") else {
        return Ok(Vec::new());
    };
    let arr = val
        .as_arr()
        .ok_or_else(|| "'cal_defs' must be a JSON array".to_string())?;

    let mut defs = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let m = item
            .as_obj()
            .ok_or_else(|| format!("cal_defs[{idx}] must be a JSON object"))?;
        let id = m.get("id").and_then(JsonVal::as_str).map(str::to_string);
        let kind = m
            .get("kind")
            .and_then(JsonVal::as_str)
            .ok_or_else(|| format!("cal_defs[{idx}] missing required 'kind'"))
            .and_then(CalDefKind::parse)?;
        let name = m
            .get("name")
            .and_then(JsonVal::as_str)
            .ok_or_else(|| format!("cal_defs[{idx}] missing required 'name'"))?
            .to_string();
        let description = m
            .get("description")
            .and_then(JsonVal::as_str)
            .unwrap_or("")
            .to_string();
        let category = m
            .get("category")
            .and_then(JsonVal::as_str)
            .unwrap_or("")
            .to_string();
        let symbol = m
            .get("symbol")
            .and_then(JsonVal::as_str)
            .map(str::to_string);
        let address = match m.get("address") {
            Some(v) => Some(v.as_u32()?),
            None => None,
        };
        if symbol.is_some() && address.is_some() {
            return Err(format!(
                "cal_defs[{idx}] ('{name}') cannot specify both 'symbol' and 'address'"
            ));
        }
        let offset = match m.get("offset") {
            Some(v) => v.as_u32()?,
            None => 0,
        };
        let data_type = m
            .get("type")
            .and_then(JsonVal::as_str)
            .ok_or_else(|| format!("cal_defs[{idx}] ('{name}') missing required 'type'"))
            .and_then(CalDataType::parse)?;

        let (rows, cols) = match kind {
            CalDefKind::Scalar => (1u16, 1u16),
            CalDefKind::Table1D => {
                let count_val = m
                    .get("count")
                    .or_else(|| m.get("cols"))
                    .ok_or_else(|| format!("cal_defs[{idx}] ('{name}') missing 'count'"))?;
                let c = u16::try_from(count_val.as_u32()?)
                    .map_err(|_| format!("cal_defs[{idx}] ('{name}') count out of u16 range"))?;
                if c == 0 {
                    return Err(format!("cal_defs[{idx}] ('{name}') count must be > 0"));
                }
                (1u16, c)
            }
            CalDefKind::Table2D => {
                let r_val = m
                    .get("rows")
                    .ok_or_else(|| format!("cal_defs[{idx}] ('{name}') missing 'rows'"))?;
                let c_val = m
                    .get("cols")
                    .ok_or_else(|| format!("cal_defs[{idx}] ('{name}') missing 'cols'"))?;
                let r = u16::try_from(r_val.as_u32()?)
                    .map_err(|_| format!("cal_defs[{idx}] ('{name}') rows out of u16 range"))?;
                let c = u16::try_from(c_val.as_u32()?)
                    .map_err(|_| format!("cal_defs[{idx}] ('{name}') cols out of u16 range"))?;
                if r == 0 || c == 0 {
                    return Err(format!(
                        "cal_defs[{idx}] ('{name}') rows and cols must be > 0"
                    ));
                }
                (r, c)
            }
        };

        let col_major = match m.get("major_order").and_then(JsonVal::as_str) {
            None | Some("row") | Some("row_major") => false,
            Some("col") | Some("col_major") | Some("column") => true,
            Some(other) => {
                return Err(format!(
                    "cal_defs[{idx}] ('{name}') invalid major_order '{other}' (expected 'row' or 'col')"
                ));
            }
        };

        let units = m
            .get("units")
            .and_then(JsonVal::as_str)
            .unwrap_or("")
            .to_string();
        let equation = m
            .get("equation")
            .and_then(JsonVal::as_str)
            .unwrap_or("X")
            .to_string();
        let decimals = match m.get("decimals") {
            Some(v) => u8::try_from(v.as_u32()?)
                .map_err(|_| format!("cal_defs[{idx}] ('{name}') decimals out of u8 range"))?,
            None => {
                if equation == "X" {
                    0
                } else {
                    2
                }
            }
        };
        let min = m.get("min").map(JsonVal::as_f64).transpose()?;
        let max = m.get("max").map(JsonVal::as_f64).transpose()?;
        let x_axis = m
            .get("x_axis")
            .map(|v| parse_axis_manifest(v, "x_axis"))
            .transpose()?;
        let y_axis = m
            .get("y_axis")
            .map(|v| parse_axis_manifest(v, "y_axis"))
            .transpose()?;

        defs.push(CalDefManifest {
            id,
            kind,
            name,
            description,
            category,
            symbol,
            address,
            offset,
            data_type,
            rows,
            cols,
            col_major,
            units,
            equation,
            decimals,
            min,
            max,
            x_axis,
            y_axis,
        });
    }
    Ok(defs)
}

pub fn load_manifest(path: &Path) -> Result<PatchManifest, String> {
    let src = std::fs::read_to_string(path)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    parse_manifest_str(&src)
}

pub fn parse_manifest_str(src: &str) -> Result<PatchManifest, String> {
    let root = JsonParser::new(src).parse_val()?;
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
    let code_cave = parse_cave_policy(obj, "code_cave")?;
    let cal_cave = parse_cave_policy(obj, "cal_cave")?;
    let patch_ram = parse_ram_spec(obj, "patch_ram")?;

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
            let orig_bytes = match m.get("orig_bytes") {
                Some(JsonVal::Null) | None => None,
                Some(JsonVal::Str(s)) => Some(parse_hex_bytes(s)?),
                Some(_) => return Err("hook 'orig_bytes' must be a hex string".into()),
            };
            hooks.push(HookSpec {
                enabled,
                address,
                kind,
                target_symbol,
                target_address,
                orig_bytes,
            });
        }
    }

    let cal_defs = parse_cal_defs(obj)?;

    Ok(PatchManifest {
        name,
        sw_id,
        stock,
        code_cave,
        cal_cave,
        patch_ram,
        hooks,
        cal_defs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_caves_default_to_auto_while_explicit_address_pins() {
        let auto_json = r#"{
            "name": "swg_s50",
            "sw_id": "SC800S50",
            "hooks": [
                { "address": "0x80194B80", "kind": "call", "target_symbol": "scoom_swg_axis1" }
            ]
        }"#;
        let m = parse_manifest_str(auto_json).unwrap();
        assert!(!m.code_cave.is_pinned());
        assert!(!m.cal_cave.is_pinned());
        assert_eq!(m.hooks.len(), 1);

        let pinned_json = r#"{
            "name": "pinned_cal",
            "sw_id": "SC800S50",
            "code_cave": "auto",
            "cal_cave": { "address": "0x8087D000", "max_size": "0x1000" }
        }"#;
        let m2 = parse_manifest_str(pinned_json).unwrap();
        assert!(!m2.code_cave.is_pinned());
        assert_eq!(m2.cal_cave.pinned_address(), Some(0x8087_D000));
        assert_eq!(m2.cal_cave.max_size(), Some(0x1000));
    }

    #[test]
    fn parses_cal_defs_and_utf8_strings() {
        let json = r#"{
            "name": "mm_test",
            "sw_id": "SC800S50",
            "cal_defs": [
                {
                    "id": "x_rpm",
                    "kind": "table1d",
                    "name": "RPM — Axis",
                    "symbol": "CAL_SYM",
                    "offset": "0x0A",
                    "type": "u16",
                    "count": 12,
                    "units": "RPM"
                },
                {
                    "kind": "table2d",
                    "name": "Boost Map",
                    "symbol": "CAL_SYM",
                    "offset": "0x32",
                    "type": "u16",
                    "rows": 8,
                    "cols": 12,
                    "units": "hPa",
                    "equation": "X/12.060177",
                    "decimals": 1,
                    "x_axis": "x_rpm",
                    "y_axis": { "symbol": "CAL_SYM", "offset": "0x22", "type": "u16", "units": "gear" }
                }
            ]
        }"#;
        let m = parse_manifest_str(json).unwrap();
        assert_eq!(m.cal_defs.len(), 2);
        assert_eq!(m.cal_defs[0].name, "RPM — Axis");
        assert_eq!(m.cal_defs[0].cols, 12);
        assert!(matches!(
            m.cal_defs[1].x_axis,
            Some(AxisSpecManifest::Ref(ref r)) if r == "x_rpm"
        ));
        assert!(matches!(
            m.cal_defs[1].y_axis,
            Some(AxisSpecManifest::Inline { offset: 0x22, .. })
        ));
    }

    #[test]
    fn rejects_reserved_simostools_vw_flash_patch_ram() {
        let bad_uncached = r#"{
            "name": "bad_ram",
            "sw_id": "SC800S50",
            "patch_ram": { "address": "0xB001E700", "max_size": "0x100" }
        }"#;
        let err = parse_manifest_str(bad_uncached).unwrap_err();
        assert!(err.contains("SIMOSTOOLS_VW_FLASH_HSL"), "got: {err}");

        let bad_zero_size = r#"{
            "name": "bad_ram_zero",
            "sw_id": "SC800S50",
            "patch_ram": { "address": "0xB001E700", "max_size": "0x0" }
        }"#;
        let err = parse_manifest_str(bad_zero_size).unwrap_err();
        assert!(err.contains("SIMOSTOOLS_VW_FLASH_HSL"), "got: {err}");

        let bad_cached = r#"{
            "name": "bad_ram_cached",
            "sw_id": "SCGA050",
            "patch_ram": { "address": "0x9001E800", "max_size": "0x100" }
        }"#;
        let err = parse_manifest_str(bad_cached).unwrap_err();
        assert!(err.contains("SIMOSTOOLS_VW_FLASH_HSL_CACHED"), "got: {err}");

        let ok_multimap = r#"{
            "name": "ok_ram",
            "sw_id": "SC800S50",
            "patch_ram": { "address": "0xD000F900", "max_size": "0x0300" }
        }"#;
        let m = parse_manifest_str(ok_multimap).unwrap();
        assert_eq!(m.patch_ram.address, 0xD000_F900);
        assert_eq!(m.patch_ram.max_size, 0x0300);
    }

    #[test]
    fn parses_hook_orig_bytes_hex() {
        assert_eq!(
            parse_hex_bytes("6d f7 d3 84").unwrap(),
            vec![0x6D, 0xF7, 0xD3, 0x84]
        );
        assert_eq!(
            parse_hex_bytes("6DF7D384").unwrap(),
            vec![0x6D, 0xF7, 0xD3, 0x84]
        );
        assert_eq!(
            parse_hex_bytes("0x6d f7 d3 84").unwrap(),
            vec![0x6D, 0xF7, 0xD3, 0x84]
        );
        assert!(parse_hex_bytes("").is_err());
        assert!(parse_hex_bytes("6df").is_err());
        assert!(parse_hex_bytes("6d zz d3 84").is_err());

        let json = r#"{
            "name": "hook_orig_test",
            "sw_id": "SC800S50",
            "hooks": [
                {
                    "address": "0x80194B80",
                    "kind": "call",
                    "target_symbol": "scoom_swg_axis1",
                    "orig_bytes": "6d f7 d3 84"
                },
                {
                    "address": "0x80194B94",
                    "kind": "call",
                    "target_symbol": "scoom_swg_axis2",
                    "orig_bytes": "6DF7C984"
                }
            ]
        }"#;
        let m = parse_manifest_str(json).unwrap();
        assert_eq!(
            m.hooks[0].orig_bytes.as_deref(),
            Some(&[0x6D, 0xF7, 0xD3, 0x84][..])
        );
        assert_eq!(
            m.hooks[1].orig_bytes.as_deref(),
            Some(&[0x6D, 0xF7, 0xC9, 0x84][..])
        );
    }

    #[test]
    fn parses_oem_address_on_cal_defs_and_rejects_symbol_conflict() {
        let ok_json = r#"{
            "name": "swg_oem_cal",
            "sw_id": "SC800S50",
            "cal_defs": [
                {
                    "id": "swg_x_rpm",
                    "kind": "table1d",
                    "name": "SWG X-Axis: Engine Speed (n)",
                    "address": "0xA08196FC",
                    "type": "u16",
                    "count": 16,
                    "units": "RPM"
                }
            ]
        }"#;
        let m = parse_manifest_str(ok_json).unwrap();
        assert_eq!(m.cal_defs[0].address, Some(0xA081_96FC));
        assert_eq!(m.cal_defs[0].symbol, None);

        let conflict_json = r#"{
            "name": "bad_cal",
            "sw_id": "SC800S50",
            "cal_defs": [
                {
                    "kind": "scalar",
                    "name": "Conflict",
                    "symbol": "CAL_SYM",
                    "address": "0xA0802CE8",
                    "type": "u16"
                }
            ]
        }"#;
        let err = parse_manifest_str(conflict_json).unwrap_err();
        assert!(err.contains("both 'symbol' and 'address'"), "got: {err}");
    }
}
