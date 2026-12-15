//! Calibration definition metadata (`CalDef`) embedded in `.stp` v2 (`STPC` trailer)
//! for generating TunerPro `.xdf` and generic `.xml` files at dynamic injection time.

pub const STP_CAL_TRAILER_MAGIC: &[u8; 4] = b"STPC";
pub const STP_CAL_TRAILER_VERSION: u16 = 1;

const FLAG_COL_MAJOR: u8 = 0x01;
const FLAG_HAS_MIN: u8 = 0x02;
const FLAG_HAS_MAX: u8 = 0x04;
const FLAG_HAS_X_AXIS: u8 = 0x08;
const FLAG_HAS_Y_AXIS: u8 = 0x10;

/// Primitive binary element type stored in Simos 18 flash (little-endian TriCore TC1791).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CalDataType {
    U8 = 0,
    I8 = 1,
    U16 = 2,
    I16 = 3,
    U32 = 4,
    I32 = 5,
    F32 = 6,
}

impl CalDataType {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::U8),
            1 => Ok(Self::I8),
            2 => Ok(Self::U16),
            3 => Ok(Self::I16),
            4 => Ok(Self::U32),
            5 => Ok(Self::I32),
            6 => Ok(Self::F32),
            _ => Err(format!("unknown calibration data type tag: {v}")),
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "u8" | "uint8" => Ok(Self::U8),
            "i8" | "int8" | "s8" => Ok(Self::I8),
            "u16" | "uint16" => Ok(Self::U16),
            "i16" | "int16" | "s16" => Ok(Self::I16),
            "u32" | "uint32" => Ok(Self::U32),
            "i32" | "int32" | "s32" => Ok(Self::I32),
            "f32" | "float" | "float32" => Ok(Self::F32),
            other => Err(format!(
                "unsupported calibration data type '{other}' (expected u8/i8/u16/i16/u32/i32/f32)"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16 => "u16",
            Self::I16 => "i16",
            Self::U32 => "u32",
            Self::I32 => "i32",
            Self::F32 => "f32",
        }
    }

    pub const fn bit_size(self) -> u8 {
        match self {
            Self::U8 | Self::I8 => 8,
            Self::U16 | Self::I16 => 16,
            Self::U32 | Self::I32 | Self::F32 => 32,
        }
    }

    pub const fn byte_size(self) -> u32 {
        (self.bit_size() / 8) as u32
    }

    /// TunerPro `<EMBEDDEDDATA mmedtypeflags="...">` bitmask for little-endian TC1791.
    /// - Bit 0 (`0x01`): signed
    /// - Bit 1 (`0x02`): LSB first (little-endian)
    /// - Bit 16 (`0x10000`): IEEE 754 floating point
    pub const fn xdf_type_flags(self) -> u32 {
        match self {
            Self::U8 => 0x00,
            Self::I8 => 0x01,
            Self::U16 | Self::U32 => 0x02,
            Self::I16 | Self::I32 => 0x03,
            Self::F32 => 0x0001_0003,
        }
    }
}

/// Calibration parameter shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CalDefKind {
    Scalar = 0,
    Table1D = 1,
    Table2D = 2,
}

impl CalDefKind {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::Scalar),
            1 => Ok(Self::Table1D),
            2 => Ok(Self::Table2D),
            _ => Err(format!("unknown calibration definition kind: {v}")),
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "scalar" | "constant" | "const" => Ok(Self::Scalar),
            "table1d" | "1d" | "axis" | "curve" => Ok(Self::Table1D),
            "table2d" | "2d" | "map" | "table" => Ok(Self::Table2D),
            other => Err(format!(
                "unsupported calibration kind '{other}' (expected scalar, table1d, or table2d)"
            )),
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Table1D => "table1d",
            Self::Table2D => "table2d",
        }
    }
}

/// Flash-backed axis descriptor for a 1D/2D table (offset relative to `CAL_CAVE` base).
#[derive(Debug, Clone, PartialEq)]
pub struct CalAxisSpec {
    pub cal_offset: u32,
    pub data_type: CalDataType,
    pub count: u16,
    pub units: String,
    pub equation: String,
    pub decimals: u8,
}

impl CalAxisSpec {
    pub const fn byte_len(&self) -> u32 {
        self.count as u32 * self.data_type.byte_size()
    }
}

/// Resolved calibration parameter stored in the `.stp` `STPC` trailer.
#[derive(Debug, Clone, PartialEq)]
pub struct CalDef {
    pub kind: CalDefKind,
    pub name: String,
    pub description: String,
    pub category: String,
    /// Byte offset relative to `CAL_CAVE` base address.
    pub cal_offset: u32,
    pub data_type: CalDataType,
    /// Row count (`1` for `Scalar` / `Table1D`, Y dimension for `Table2D`).
    pub rows: u16,
    /// Column count (`1` for `Scalar`, element count for `Table1D`, X dimension for `Table2D`).
    pub cols: u16,
    /// Column-major storage flag (`false` = standard C/Rust row-major `[[T; cols]; rows]`).
    pub col_major: bool,
    pub units: String,
    pub equation: String,
    pub decimals: u8,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub x_axis: Option<CalAxisSpec>,
    pub y_axis: Option<CalAxisSpec>,
}

fn write_str(buf: &mut Vec<u8>, s: &str, field: &str) -> Result<(), String> {
    let bytes = s.as_bytes();
    if bytes.len() > u16::MAX as usize {
        return Err(format!("cal_def {field} exceeds 65535 bytes"));
    }
    buf.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    buf.extend_from_slice(bytes);
    Ok(())
}

fn read_u16_le(data: &[u8], pos: &mut usize) -> Result<u16, String> {
    let s = data
        .get(*pos..*pos + 2)
        .ok_or_else(|| "truncated STPC trailer (u16)".to_string())?;
    *pos += 2;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    let s = data
        .get(*pos..*pos + 4)
        .ok_or_else(|| "truncated STPC trailer (u32)".to_string())?;
    *pos += 4;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f64_le(data: &[u8], pos: &mut usize) -> Result<f64, String> {
    let s = data
        .get(*pos..*pos + 8)
        .ok_or_else(|| "truncated STPC trailer (f64)".to_string())?;
    *pos += 8;
    Ok(f64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

fn read_str(data: &[u8], pos: &mut usize) -> Result<String, String> {
    let len = read_u16_le(data, pos)? as usize;
    let s = data
        .get(*pos..*pos + len)
        .ok_or_else(|| "truncated STPC trailer (string)".to_string())?;
    *pos += len;
    Ok(String::from_utf8_lossy(s).into_owned())
}

fn write_axis(buf: &mut Vec<u8>, axis: &CalAxisSpec) -> Result<(), String> {
    buf.extend_from_slice(&axis.cal_offset.to_le_bytes());
    buf.push(axis.data_type as u8);
    buf.push(axis.decimals);
    buf.extend_from_slice(&axis.count.to_le_bytes());
    write_str(buf, &axis.units, "axis.units")?;
    write_str(buf, &axis.equation, "axis.equation")?;
    Ok(())
}

fn read_axis(data: &[u8], pos: &mut usize) -> Result<CalAxisSpec, String> {
    let cal_offset = read_u32_le(data, pos)?;
    if *pos + 2 > data.len() {
        return Err("truncated STPC trailer (axis header)".into());
    }
    let data_type = CalDataType::from_u8(data[*pos])?;
    let decimals = data[*pos + 1];
    *pos += 2;
    let count = read_u16_le(data, pos)?;
    let units = read_str(data, pos)?;
    let equation = read_str(data, pos)?;
    Ok(CalAxisSpec {
        cal_offset,
        data_type,
        count,
        units,
        equation,
        decimals,
    })
}

/// Append the `STPC` calibration-definition trailer to `buf`.
pub fn write_cal_defs_trailer(buf: &mut Vec<u8>, defs: &[CalDef]) -> Result<(), String> {
    buf.extend_from_slice(STP_CAL_TRAILER_MAGIC);
    buf.extend_from_slice(&STP_CAL_TRAILER_VERSION.to_le_bytes());
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&(defs.len() as u32).to_le_bytes());

    for d in defs {
        let mut flags = 0u8;
        if d.col_major {
            flags |= FLAG_COL_MAJOR;
        }
        if d.min.is_some() {
            flags |= FLAG_HAS_MIN;
        }
        if d.max.is_some() {
            flags |= FLAG_HAS_MAX;
        }
        if d.x_axis.is_some() {
            flags |= FLAG_HAS_X_AXIS;
        }
        if d.y_axis.is_some() {
            flags |= FLAG_HAS_Y_AXIS;
        }

        buf.push(d.kind as u8);
        buf.push(d.data_type as u8);
        buf.push(d.decimals);
        buf.push(flags);
        buf.extend_from_slice(&d.cal_offset.to_le_bytes());
        buf.extend_from_slice(&d.rows.to_le_bytes());
        buf.extend_from_slice(&d.cols.to_le_bytes());
        write_str(buf, &d.name, "name")?;
        write_str(buf, &d.description, "description")?;
        write_str(buf, &d.category, "category")?;
        write_str(buf, &d.units, "units")?;
        write_str(buf, &d.equation, "equation")?;
        if let Some(min) = d.min {
            buf.extend_from_slice(&min.to_le_bytes());
        }
        if let Some(max) = d.max {
            buf.extend_from_slice(&max.to_le_bytes());
        }
        if let Some(ax) = &d.x_axis {
            write_axis(buf, ax)?;
        }
        if let Some(ax) = &d.y_axis {
            write_axis(buf, ax)?;
        }
    }

    Ok(())
}

/// Parse an `STPC` calibration-definition trailer starting at `payload[*pos..]`.
pub fn read_cal_defs_trailer(payload: &[u8], pos: &mut usize) -> Result<Vec<CalDef>, String> {
    if *pos + 4 > payload.len() || &payload[*pos..*pos + 4] != STP_CAL_TRAILER_MAGIC {
        return Err("missing 'STPC' calibration definition trailer in .stp file".into());
    }
    *pos += 4;
    let ver = read_u16_le(payload, pos)?;
    if ver != STP_CAL_TRAILER_VERSION {
        return Err(format!(
            "unsupported STPC calibration trailer version {ver} (expected {STP_CAL_TRAILER_VERSION})"
        ));
    }
    let _reserved = read_u16_le(payload, pos)?;
    let count = read_u32_le(payload, pos)? as usize;

    let mut defs = Vec::with_capacity(count);
    for _ in 0..count {
        if *pos + 4 > payload.len() {
            return Err("truncated STPC calibration entry header".into());
        }
        let kind = CalDefKind::from_u8(payload[*pos])?;
        let data_type = CalDataType::from_u8(payload[*pos + 1])?;
        let decimals = payload[*pos + 2];
        let flags = payload[*pos + 3];
        *pos += 4;

        let cal_offset = read_u32_le(payload, pos)?;
        let rows = read_u16_le(payload, pos)?;
        let cols = read_u16_le(payload, pos)?;
        let name = read_str(payload, pos)?;
        let description = read_str(payload, pos)?;
        let category = read_str(payload, pos)?;
        let units = read_str(payload, pos)?;
        let equation = read_str(payload, pos)?;

        let min = if (flags & FLAG_HAS_MIN) != 0 {
            Some(read_f64_le(payload, pos)?)
        } else {
            None
        };
        let max = if (flags & FLAG_HAS_MAX) != 0 {
            Some(read_f64_le(payload, pos)?)
        } else {
            None
        };
        let x_axis = if (flags & FLAG_HAS_X_AXIS) != 0 {
            Some(read_axis(payload, pos)?)
        } else {
            None
        };
        let y_axis = if (flags & FLAG_HAS_Y_AXIS) != 0 {
            Some(read_axis(payload, pos)?)
        } else {
            None
        };

        defs.push(CalDef {
            kind,
            name,
            description,
            category,
            cal_offset,
            data_type,
            rows,
            cols,
            col_major: (flags & FLAG_COL_MAJOR) != 0,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stpc_trailer_roundtrip() {
        let defs = vec![
            CalDef {
                kind: CalDefKind::Scalar,
                name: "Map Count".into(),
                description: "Number of active maps".into(),
                category: "MultiMap".into(),
                cal_offset: 0x00,
                data_type: CalDataType::U8,
                rows: 1,
                cols: 1,
                col_major: false,
                units: "".into(),
                equation: "X".into(),
                decimals: 0,
                min: Some(1.0),
                max: Some(5.0),
                x_axis: None,
                y_axis: None,
            },
            CalDef {
                kind: CalDefKind::Table2D,
                name: "Map 1 put_sp".into(),
                description: "Boost setpoint ceiling".into(),
                category: "MultiMap".into(),
                cal_offset: 0x32,
                data_type: CalDataType::U16,
                rows: 8,
                cols: 12,
                col_major: false,
                units: "hPa".into(),
                equation: "X/12.060177".into(),
                decimals: 1,
                min: Some(0.0),
                max: Some(4000.0),
                x_axis: Some(CalAxisSpec {
                    cal_offset: 0x0A,
                    data_type: CalDataType::U16,
                    count: 12,
                    units: "RPM".into(),
                    equation: "X".into(),
                    decimals: 0,
                }),
                y_axis: Some(CalAxisSpec {
                    cal_offset: 0x22,
                    data_type: CalDataType::U16,
                    count: 8,
                    units: "gear".into(),
                    equation: "X".into(),
                    decimals: 0,
                }),
            },
        ];

        let mut buf = Vec::new();
        write_cal_defs_trailer(&mut buf, &defs).unwrap();
        let mut pos = 0;
        let parsed = read_cal_defs_trailer(&buf, &mut pos).unwrap();
        assert_eq!(pos, buf.len());
        assert_eq!(parsed, defs);
    }
}
