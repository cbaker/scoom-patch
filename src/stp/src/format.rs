//! Scoom Patch (`.stp`) v1 & v2 binary format, TC1791 flash mapping, and TriCore hook encoding.
//!
//! Binary Layout (little-endian):
//!   Header (72 bytes / 0x48):
//!     0x00..0x08 (8B)  : Magic "SCOOMSTP"
//!     0x08..0x0A (2B)  : u16 version (1 = fixed hunks, 2 = relocatable + symbol metadata)
//!     0x0A..0x0C (2B)  : u16 flags (bit 0 = STP_FLAG_RELOCATABLE)
//!     0x0C..0x10 (4B)  : u32 target_size (0x00400000 for 4 MiB Simos 18)
//!     0x10..0x20 (16B) : UTF-8 SW ID, NUL-padded (e.g. "SC800S50")
//!     0x20..0x40 (32B) : UTF-8 patch name, NUL-padded
//!     0x40..0x44 (4B)  : u32 hunk_count
//!     0x44..0x48 (4B)  : u32 payload_crc32 (IEEE CRC32 over bytes 0x48..EOF)
//!
//!   Hunks (repeated `hunk_count` times starting at 0x48):
//!     +0x00 (1B) : u8 kind (0=raw, 1=code_cave, 2=cal_cave, 3=hook_call, 4=hook_j, 5=hook_ptr32)
//!     +0x01 (3B) : reserved (0)
//!     +0x04 (4B) : u32 tc1791_address (cached PFLASH0/PFLASH1 address)
//!     +0x08 (4B) : u32 file_offset (flat 4 MiB firmware offset)
//!     +0x0C (4B) : u32 length (N)
//!     +0x10 (NB) : orig_bytes (expected stock bytes)
//!     +0x10+N (NB): patch_bytes (replacement bytes at default placement)
//!
//!   Optional v2 Relocation & Symbol Trailer (present when `version == 2` and `STP_FLAG_RELOCATABLE`):
//!     Magic "STPR" (4B) + code/cal cave descriptors + TriCore relocations + exported symbols + symbolic hooks.

use crate::caldef::{CalDef, read_cal_defs_trailer, write_cal_defs_trailer};
use crate::elf::ExportedSymbol;
use crate::reloc::{RelocDomain, SectionId, StpReloc};

pub const STP_MAGIC: &[u8; 8] = b"SCOOMSTP";
pub const STP_RELOC_TRAILER_MAGIC: &[u8; 4] = b"STPR";
pub const STP_VERSION_V1: u16 = 1;
pub const STP_VERSION_V2: u16 = 2;
pub const STP_FLAG_RELOCATABLE: u16 = 0x0001;
pub const STP_FLAG_CAL_DEFS: u16 = 0x0002;
pub const STP_HEADER_SIZE: usize = 72;

pub const PFLASH0_BASE: u32 = 0x8000_0000;
pub const PFLASH0_SIZE: u32 = 0x0020_0000;
pub const PFLASH0_UNCACHED: u32 = 0xA000_0000;
pub const PFLASH1_BASE: u32 = 0x8080_0000;
pub const PFLASH1_SIZE: u32 = 0x0020_0000;
pub const PFLASH1_UNCACHED: u32 = 0xA080_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum HunkKind {
    Raw = 0,
    CodeCave = 1,
    CalCave = 2,
    HookCall = 3,
    HookJump = 4,
    HookPtr32 = 5,
}

impl HunkKind {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::Raw),
            1 => Ok(Self::CodeCave),
            2 => Ok(Self::CalCave),
            3 => Ok(Self::HookCall),
            4 => Ok(Self::HookJump),
            5 => Ok(Self::HookPtr32),
            _ => Err(format!("unknown .stp hunk kind: {v}")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::CodeCave => "code-cave",
            Self::CalCave => "cal-cave",
            Self::HookCall => "hook-call",
            Self::HookJump => "hook-j",
            Self::HookPtr32 => "hook-ptr32",
        }
    }

    pub fn hook_kind_str(self) -> Option<&'static str> {
        match self {
            Self::HookCall => Some("call"),
            Self::HookJump => Some("j"),
            Self::HookPtr32 => Some("ptr32"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StpHunk {
    pub kind: HunkKind,
    pub address: u32,
    pub offset: u32,
    pub orig_bytes: Vec<u8>,
    pub patch_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StpCaveMeta {
    pub present: bool,
    pub pinned: bool,
    pub align: u32,
    pub default_address: u32,
}

impl Default for StpCaveMeta {
    fn default() -> Self {
        Self {
            present: false,
            pinned: false,
            align: 4,
            default_address: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StpSymbolicHook {
    pub kind: HunkKind,
    pub domain: RelocDomain,
    pub hook_address: u32,
    pub target_offset_or_addr: i32,
}

impl StpSymbolicHook {
    pub fn resolve_target(
        &self,
        code_base: Option<u32>,
        cal_base: Option<u32>,
    ) -> Result<u32, String> {
        match self.domain {
            RelocDomain::CodeCave => {
                let base = code_base.ok_or_else(|| {
                    format!(
                        "hook at 0x{:08x} targets CODE_CAVE, but patch has no CODE_CAVE",
                        self.hook_address
                    )
                })?;
                Ok((base as i64 + self.target_offset_or_addr as i64) as u32)
            }
            RelocDomain::CalCave => {
                let base = cal_base.ok_or_else(|| {
                    format!(
                        "hook at 0x{:08x} targets CAL_CAVE, but patch has no CAL_CAVE",
                        self.hook_address
                    )
                })?;
                Ok((base as i64 + self.target_offset_or_addr as i64) as u32)
            }
            RelocDomain::ExternalFixed => Ok(self.target_offset_or_addr as u32),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StpRelocMeta {
    pub code_cave: StpCaveMeta,
    pub cal_cave: StpCaveMeta,
    pub relocs: Vec<StpReloc>,
    pub symbols: Vec<ExportedSymbol>,
    pub hooks: Vec<StpSymbolicHook>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StpPatch {
    pub version: u16,
    pub flags: u16,
    pub target_size: u32,
    pub sw_id: String,
    pub name: String,
    pub payload_crc32: u32,
    pub hunks: Vec<StpHunk>,
    pub reloc_meta: Option<StpRelocMeta>,
    pub cal_defs: Vec<CalDef>,
}

/// Standard IEEE 802.3 CRC32 (matches `zlib.crc32`).
pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

pub fn file_offset_to_simos18_addr(offset: u32) -> Result<(u32, &'static str), String> {
    if offset < PFLASH0_SIZE {
        Ok((PFLASH0_BASE + offset, "PFLASH0"))
    } else if offset < PFLASH0_SIZE + PFLASH1_SIZE {
        Ok((PFLASH1_BASE + (offset - PFLASH0_SIZE), "PFLASH1"))
    } else {
        Err(format!(
            "file offset 0x{offset:06x} is outside 4 MiB Simos 18 flash range"
        ))
    }
}

pub fn simos18_addr_to_file_offset(addr: u32) -> Result<u32, String> {
    if (PFLASH0_BASE..PFLASH0_BASE + PFLASH0_SIZE).contains(&addr) {
        Ok(addr - PFLASH0_BASE)
    } else if (PFLASH0_UNCACHED..PFLASH0_UNCACHED + PFLASH0_SIZE).contains(&addr) {
        Ok(addr - PFLASH0_UNCACHED)
    } else if (PFLASH1_BASE..PFLASH1_BASE + PFLASH1_SIZE).contains(&addr) {
        Ok(PFLASH0_SIZE + (addr - PFLASH1_BASE))
    } else if (PFLASH1_UNCACHED..PFLASH1_UNCACHED + PFLASH1_SIZE).contains(&addr) {
        Ok(PFLASH0_SIZE + (addr - PFLASH1_UNCACHED))
    } else {
        Err(format!(
            "address 0x{addr:08x} is outside Simos 18 PFLASH0/PFLASH1 (cached or uncached)"
        ))
    }
}

/// Encode a TriCore TC1791 32-bit `call`, `j`, or `ptr32` hook.
pub fn encode_tricore_hook(
    kind: &str,
    pc: u32,
    target: u32,
) -> Result<(HunkKind, [u8; 4]), String> {
    if kind == "ptr32" {
        return Ok((HunkKind::HookPtr32, target.to_le_bytes()));
    }

    let (hunk_kind, opcode): (HunkKind, u32) = match kind {
        "call" => (HunkKind::HookCall, 0x6D),
        "j" => (HunkKind::HookJump, 0x1D),
        _ => {
            return Err(format!(
                "unsupported hook kind '{kind}' (expected 'call', 'j', or 'ptr32')"
            ));
        }
    };

    let delta = (target as i64) - (pc as i64);
    if (delta & 1) != 0 {
        return Err(format!(
            "TriCore {kind} target 0x{target:08x} must be halfword-aligned relative to 0x{pc:08x}"
        ));
    }
    let disp24 = delta >> 1;
    if !(-(1 << 23)..(1 << 23)).contains(&disp24) {
        return Err(format!(
            "TriCore {kind} displacement 0x{delta:x} out of +-16 MiB range"
        ));
    }

    let disp24_u = (disp24 as u32) & 0x00FF_FFFF;
    let word = opcode | (((disp24_u >> 16) & 0xFF) << 8) | ((disp24_u & 0xFFFF) << 16);
    Ok((hunk_kind, word.to_le_bytes()))
}

/// Inverse of [`encode_tricore_hook`]: decode the target address from a 4-byte TriCore
/// `call`, `j`, or `ptr32` hook at `pc`. Returns `None` if the opcode does not match `kind`.
pub fn decode_tricore_hook(kind: HunkKind, pc: u32, bytes: [u8; 4]) -> Option<u32> {
    let word = u32::from_le_bytes(bytes);
    match kind {
        HunkKind::HookPtr32 => Some(word),
        HunkKind::HookCall | HunkKind::HookJump => {
            let expected_opcode = match kind {
                HunkKind::HookCall => 0x6D,
                HunkKind::HookJump => 0x1D,
                _ => unreachable!(),
            };
            if (word & 0xFF) != expected_opcode {
                return None;
            }
            let disp24_u = (((word >> 8) & 0xFF) << 16) | ((word >> 16) & 0xFFFF);
            let disp24 = ((disp24_u << 8) as i32) >> 8;
            Some((pc as i64 + (disp24 as i64) * 2) as u32)
        }
        _ => None,
    }
}

fn write_fixed_str(buf: &mut Vec<u8>, s: &str, len: usize) {
    let bytes = s.as_bytes();
    let copy_len = bytes.len().min(len);
    buf.extend_from_slice(&bytes[..copy_len]);
    buf.resize(buf.len() + (len - copy_len), 0);
}

fn read_fixed_str(slice: &[u8]) -> String {
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).into_owned()
}

fn read_u16_le(data: &[u8], off: usize) -> Result<u16, String> {
    let s = data
        .get(off..off + 2)
        .ok_or_else(|| format!("truncated .stp at 0x{off:x}"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Result<u32, String> {
    let s = data
        .get(off..off + 4)
        .ok_or_else(|| format!("truncated .stp at 0x{off:x}"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_i32_le(data: &[u8], off: usize) -> Result<i32, String> {
    Ok(read_u32_le(data, off)? as i32)
}

fn write_cave_meta(buf: &mut Vec<u8>, meta: &StpCaveMeta) {
    buf.push(u8::from(meta.present));
    buf.push(u8::from(meta.pinned));
    buf.extend_from_slice(&[0u8; 2]);
    buf.extend_from_slice(&meta.align.to_le_bytes());
    buf.extend_from_slice(&meta.default_address.to_le_bytes());
}

fn read_cave_meta(payload: &[u8], pos: &mut usize) -> Result<StpCaveMeta, String> {
    if *pos + 12 > payload.len() {
        return Err("truncated .stp v2 cave descriptor".into());
    }
    let present = payload[*pos] != 0;
    let pinned = payload[*pos + 1] != 0;
    let align = read_u32_le(payload, *pos + 4)?;
    let default_address = read_u32_le(payload, *pos + 8)?;
    *pos += 12;
    Ok(StpCaveMeta {
        present,
        pinned,
        align: align.max(4),
        default_address,
    })
}

impl StpPatch {
    pub fn is_relocatable(&self) -> bool {
        self.reloc_meta.is_some()
    }

    /// Serialize into `.stp` v1 or v2 binary bytes (sorting hunks by file offset).
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let mut sorted = self.hunks.clone();
        sorted.sort_by_key(|h| h.offset);

        // Verify no overlapping hunks inside the same .stp file
        for pair in sorted.windows(2) {
            let a_end = pair[0].offset as u64 + pair[0].patch_bytes.len() as u64;
            if a_end > pair[1].offset as u64 {
                return Err(format!(
                    "overlapping hunks at 0x{:06x} and 0x{:06x}",
                    pair[0].offset, pair[1].offset
                ));
            }
        }

        let mut payload = Vec::new();
        for h in &sorted {
            if h.orig_bytes.len() != h.patch_bytes.len() {
                return Err(format!(
                    "hunk at 0x{:06x} has mismatched orig/patch lengths",
                    h.offset
                ));
            }
            payload.push(h.kind as u8);
            payload.extend_from_slice(&[0u8; 3]);
            payload.extend_from_slice(&h.address.to_le_bytes());
            payload.extend_from_slice(&h.offset.to_le_bytes());
            payload.extend_from_slice(&(h.patch_bytes.len() as u32).to_le_bytes());
            payload.extend_from_slice(&h.orig_bytes);
            payload.extend_from_slice(&h.patch_bytes);
        }

        let (mut version, mut flags) = if let Some(meta) = &self.reloc_meta {
            payload.extend_from_slice(STP_RELOC_TRAILER_MAGIC);
            write_cave_meta(&mut payload, &meta.code_cave);
            write_cave_meta(&mut payload, &meta.cal_cave);

            payload.extend_from_slice(&(meta.relocs.len() as u32).to_le_bytes());
            for r in &meta.relocs {
                payload.push(r.section as u8);
                payload.push(r.r_type);
                payload.push(r.domain as u8);
                payload.push(0);
                payload.extend_from_slice(&r.offset.to_le_bytes());
                payload.extend_from_slice(&r.addend_or_addr.to_le_bytes());
            }

            payload.extend_from_slice(&(meta.symbols.len() as u32).to_le_bytes());
            for s in &meta.symbols {
                let name_bytes = s.name.as_bytes();
                if name_bytes.len() > u16::MAX as usize {
                    return Err(format!("symbol name too long: '{}'", s.name));
                }
                payload.push(s.section as u8);
                payload.extend_from_slice(&[0u8; 3]);
                payload.extend_from_slice(&s.offset.to_le_bytes());
                payload.extend_from_slice(&s.size.to_le_bytes());
                payload.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
                payload.extend_from_slice(name_bytes);
            }

            payload.extend_from_slice(&(meta.hooks.len() as u32).to_le_bytes());
            for hk in &meta.hooks {
                payload.push(hk.kind as u8);
                payload.push(hk.domain as u8);
                payload.extend_from_slice(&[0u8; 2]);
                payload.extend_from_slice(&hk.hook_address.to_le_bytes());
                payload.extend_from_slice(&hk.target_offset_or_addr.to_le_bytes());
            }

            (STP_VERSION_V2, self.flags | STP_FLAG_RELOCATABLE)
        } else {
            (
                self.version.max(STP_VERSION_V1),
                self.flags & !STP_FLAG_RELOCATABLE,
            )
        };

        if !self.cal_defs.is_empty() {
            write_cal_defs_trailer(&mut payload, &self.cal_defs)?;
            flags |= STP_FLAG_CAL_DEFS;
            version = version.max(STP_VERSION_V2);
        } else {
            flags &= !STP_FLAG_CAL_DEFS;
        }

        let crc = crc32_ieee(&payload);
        let mut out = Vec::with_capacity(STP_HEADER_SIZE + payload.len());
        out.extend_from_slice(STP_MAGIC);
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&self.target_size.to_le_bytes());
        write_fixed_str(&mut out, &self.sw_id, 16);
        write_fixed_str(&mut out, &self.name, 32);
        out.extend_from_slice(&(sorted.len() as u32).to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        debug_assert_eq!(out.len(), STP_HEADER_SIZE);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Parse and validate a `.stp` v1 or v2 binary buffer, including CRC32 check.
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        if data.len() < STP_HEADER_SIZE {
            return Err(format!(
                ".stp file too small ({} bytes, need >= {STP_HEADER_SIZE})",
                data.len()
            ));
        }
        if &data[0..8] != STP_MAGIC {
            return Err("invalid .stp magic (expected 'SCOOMSTP')".into());
        }

        let version = read_u16_le(data, 0x08)?;
        if version != STP_VERSION_V1 && version != STP_VERSION_V2 {
            return Err(format!(
                "unsupported .stp version {version} (expected 1 or 2)"
            ));
        }
        let flags = read_u16_le(data, 0x0A)?;
        let target_size = read_u32_le(data, 0x0C)?;
        let sw_id = read_fixed_str(&data[0x10..0x20]);
        let name = read_fixed_str(&data[0x20..0x40]);
        let hunk_count = read_u32_le(data, 0x40)? as usize;
        let expected_crc = read_u32_le(data, 0x44)?;

        let payload = &data[STP_HEADER_SIZE..];
        let actual_crc = crc32_ieee(payload);
        if actual_crc != expected_crc {
            return Err(format!(
                ".stp CRC32 mismatch: header=0x{expected_crc:08x}, computed=0x{actual_crc:08x}"
            ));
        }

        let mut hunks = Vec::with_capacity(hunk_count);
        let mut pos = 0usize;
        for i in 0..hunk_count {
            if pos + 16 > payload.len() {
                return Err(format!("truncated .stp hunk header at index {i}"));
            }
            let kind = HunkKind::from_u8(payload[pos])?;
            let address = read_u32_le(payload, pos + 4)?;
            let offset = read_u32_le(payload, pos + 8)?;
            let length = read_u32_le(payload, pos + 12)? as usize;
            pos += 16;

            if pos + 2 * length > payload.len() {
                return Err(format!("truncated .stp hunk payload at index {i}"));
            }
            let orig_bytes = payload[pos..pos + length].to_vec();
            pos += length;
            let patch_bytes = payload[pos..pos + length].to_vec();
            pos += length;

            hunks.push(StpHunk {
                kind,
                address,
                offset,
                orig_bytes,
                patch_bytes,
            });
        }

        let reloc_meta = if version == STP_VERSION_V2 && (flags & STP_FLAG_RELOCATABLE) != 0 {
            if pos + 4 > payload.len() || &payload[pos..pos + 4] != STP_RELOC_TRAILER_MAGIC {
                return Err("missing 'STPR' relocation trailer in .stp v2 file".into());
            }
            pos += 4;
            let code_cave = read_cave_meta(payload, &mut pos)?;
            let cal_cave = read_cave_meta(payload, &mut pos)?;

            let reloc_count = read_u32_le(payload, pos)? as usize;
            pos += 4;
            if pos + reloc_count * 12 > payload.len() {
                return Err("truncated .stp v2 relocation table".into());
            }
            let mut relocs = Vec::with_capacity(reloc_count);
            for _ in 0..reloc_count {
                let section = SectionId::from_u8(payload[pos])?;
                let r_type = payload[pos + 1];
                let domain = RelocDomain::from_u8(payload[pos + 2])?;
                let offset = read_u32_le(payload, pos + 4)?;
                let addend_or_addr = read_i32_le(payload, pos + 8)?;
                pos += 12;
                relocs.push(StpReloc {
                    section,
                    r_type,
                    domain,
                    offset,
                    addend_or_addr,
                });
            }

            let sym_count = read_u32_le(payload, pos)? as usize;
            pos += 4;
            let mut symbols = Vec::with_capacity(sym_count);
            for _ in 0..sym_count {
                if pos + 14 > payload.len() {
                    return Err("truncated .stp v2 symbol table".into());
                }
                let section = SectionId::from_u8(payload[pos])?;
                let offset = read_u32_le(payload, pos + 4)?;
                let size = read_u32_le(payload, pos + 8)?;
                let name_len = read_u16_le(payload, pos + 12)? as usize;
                pos += 14;
                if pos + name_len > payload.len() {
                    return Err("truncated .stp v2 symbol name".into());
                }
                let name = String::from_utf8_lossy(&payload[pos..pos + name_len]).into_owned();
                pos += name_len;
                symbols.push(ExportedSymbol {
                    name,
                    section,
                    offset,
                    size,
                });
            }

            let hook_count = read_u32_le(payload, pos)? as usize;
            pos += 4;
            if pos + hook_count * 12 > payload.len() {
                return Err("truncated .stp v2 symbolic hook table".into());
            }
            let mut hooks = Vec::with_capacity(hook_count);
            for _ in 0..hook_count {
                let kind = HunkKind::from_u8(payload[pos])?;
                let domain = RelocDomain::from_u8(payload[pos + 1])?;
                let hook_address = read_u32_le(payload, pos + 4)?;
                let target_offset_or_addr = read_i32_le(payload, pos + 8)?;
                pos += 12;
                hooks.push(StpSymbolicHook {
                    kind,
                    domain,
                    hook_address,
                    target_offset_or_addr,
                });
            }

            Some(StpRelocMeta {
                code_cave,
                cal_cave,
                relocs,
                symbols,
                hooks,
            })
        } else {
            None
        };

        let cal_defs = if version >= STP_VERSION_V2 && (flags & STP_FLAG_CAL_DEFS) != 0 {
            read_cal_defs_trailer(payload, &mut pos)?
        } else {
            Vec::new()
        };

        if pos != payload.len() {
            return Err(format!(
                "{} trailing bytes after .stp payload",
                payload.len() - pos
            ));
        }

        Ok(Self {
            version,
            flags,
            target_size,
            sw_id,
            name,
            payload_crc32: expected_crc,
            hunks,
            reloc_meta,
            cal_defs,
        })
    }

    /// Verify every hunk's `orig_bytes` matches `stock` at default placement.
    pub fn verify_stock(&self, stock: &[u8]) -> Result<Vec<usize>, String> {
        if stock.len() != self.target_size as usize {
            return Err(format!(
                "stock size 0x{:x} != patch target size 0x{:x}",
                stock.len(),
                self.target_size
            ));
        }
        let mut mismatches = Vec::new();
        for (idx, h) in self.hunks.iter().enumerate() {
            let start = h.offset as usize;
            let end = start + h.orig_bytes.len();
            if end > stock.len() || stock[start..end] != h.orig_bytes[..] {
                mismatches.push(idx);
            }
        }
        Ok(mismatches)
    }
}
