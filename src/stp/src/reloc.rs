//! TriCore TC1791 (`elf32-tricore`) relocation engine for relocatable `.stp` v2 patches.
//!
//! Bit encodings verified directly against `tricore-elf-gcc` / `tricore-elf-ld` (TC1.6):
//! - `R_TRICORE_32REL` (0x01)   : 32-bit LE `(S + A) - P`
//! - `R_TRICORE_32ABS` (0x02)   : 32-bit LE `S + A`
//! - `R_TRICORE_24REL` (0x03)   : `B`-format 24-bit signed halfword PC-relative (`call`, `j`, `jl`)
//! - `R_TRICORE_24ABS` (0x04)   : `B`-format 24-bit absolute (`calla`, `ja`, `jla`)
//! - `R_TRICORE_HIADJ` (0x06)   : `RLC`-format bits `[27:12]` = `((S + A + 0x8000) >> 16) & 0xFFFF`
//! - `R_TRICORE_LO`    (0x07)   : `RLC`-format bits `[27:12]` = `(S + A) & 0xFFFF`
//! - `R_TRICORE_LO2`   (0x08)   : `BOL`-format 16-bit signed offset (`lea`, `ld.*`, `st.*`)
//! - `R_TRICORE_15REL` (0x0B)   : `BRR`-format 15-bit signed halfword PC-relative (`jnz`, `jeq`, ...)
//! - `R_TRICORE_HI`    (0x0C)   : `RLC`-format bits `[27:12]` = `((S + A) >> 16) & 0xFFFF`
//! - `R_TRICORE_16CONST` (0x0D) : `RLC`-format bits `[27:12]` = `(S + A) & 0xFFFF`

pub const R_TRICORE_NONE: u8 = 0x00;
pub const R_TRICORE_32REL: u8 = 0x01;
pub const R_TRICORE_32ABS: u8 = 0x02;
pub const R_TRICORE_24REL: u8 = 0x03;
pub const R_TRICORE_24ABS: u8 = 0x04;
pub const R_TRICORE_HIADJ: u8 = 0x06;
pub const R_TRICORE_LO: u8 = 0x07;
pub const R_TRICORE_LO2: u8 = 0x08;
pub const R_TRICORE_15REL: u8 = 0x0B;
pub const R_TRICORE_HI: u8 = 0x0C;
pub const R_TRICORE_16CONST: u8 = 0x0D;
pub const R_TRICORE_GNU_VTENTRY: u8 = 0x32;
pub const R_TRICORE_GNU_VTINHERIT: u8 = 0x33;
pub const R_TRICORE_RELAX: u8 = 0x52;

/// Which flash section a relocation patches or targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SectionId {
    CodeCave = 0,
    CalCave = 1,
}

impl SectionId {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::CodeCave),
            1 => Ok(Self::CalCave),
            _ => Err(format!("invalid .stp v2 section id: {v}")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CodeCave => ".text (CODE_CAVE)",
            Self::CalCave => ".cal_cave (CAL_CAVE)",
        }
    }
}

/// Target address domain of a relocation (`S + A`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RelocDomain {
    /// Target lives inside `CODE_CAVE`; `target_value` is signed byte offset from `code_base`.
    CodeCave = 0,
    /// Target lives inside `CAL_CAVE`; `target_value` is signed byte offset from `cal_base`.
    CalCave = 1,
    /// Target is a fixed external ECU address (ASW helper, DSPR/LMU RAM, SFR);
    /// `target_value` is the raw 32-bit TC1791 address (reinterpreted as `u32`).
    ExternalFixed = 2,
}

impl RelocDomain {
    pub fn from_u8(v: u8) -> Result<Self, String> {
        match v {
            0 => Ok(Self::CodeCave),
            1 => Ok(Self::CalCave),
            2 => Ok(Self::ExternalFixed),
            _ => Err(format!("invalid .stp v2 relocation domain: {v}")),
        }
    }
}

/// A portable, pre-resolved TriCore relocation entry stored in `.stp` v2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StpReloc {
    /// Section being patched (`CodeCave` or `CalCave`).
    pub section: SectionId,
    /// ELF `R_TRICORE_*` relocation type code.
    pub r_type: u8,
    /// Target domain (`CodeCave`, `CalCave`, or `ExternalFixed`).
    pub domain: RelocDomain,
    /// Byte offset within `section` where the instruction/word starts.
    pub offset: u32,
    /// Signed offset from `code_base`/`cal_base`, or raw `u32` (as `i32`) for `ExternalFixed`.
    pub addend_or_addr: i32,
}

impl StpReloc {
    /// Resolve `S + A` given assigned `code_base` and `cal_base`.
    pub fn resolve_target(&self, code_base: u32, cal_base: Option<u32>) -> Result<u32, String> {
        match self.domain {
            RelocDomain::CodeCave => Ok((code_base as i64 + self.addend_or_addr as i64) as u32),
            RelocDomain::CalCave => {
                let base = cal_base.ok_or_else(|| {
                    "relocation references CAL_CAVE, but no CAL_CAVE was allocated".to_string()
                })?;
                Ok((base as i64 + self.addend_or_addr as i64) as u32)
            }
            RelocDomain::ExternalFixed => Ok(self.addend_or_addr as u32),
        }
    }
}

/// Return true if `r_type` is a linker marker / no-op relocation that need not be stored.
pub const fn is_noop_tricore_reloc(r_type: u8) -> bool {
    matches!(
        r_type,
        R_TRICORE_NONE | R_TRICORE_RELAX | R_TRICORE_GNU_VTENTRY | R_TRICORE_GNU_VTINHERIT
    )
}

/// Validate that `stp` knows how to apply `r_type` when `domain` moves (or is PC-relative).
pub fn validate_supported_reloc(r_type: u8, domain: RelocDomain) -> Result<(), String> {
    if is_noop_tricore_reloc(r_type) {
        return Ok(());
    }
    match r_type {
        R_TRICORE_32REL | R_TRICORE_32ABS | R_TRICORE_24REL | R_TRICORE_24ABS | R_TRICORE_HIADJ
        | R_TRICORE_LO | R_TRICORE_LO2 | R_TRICORE_15REL | R_TRICORE_HI | R_TRICORE_16CONST => {
            Ok(())
        }
        // Absolute fixed-address instructions (e.g. `R_TRICORE_18ABS` targeting fixed DSPR/SFR)
        // never change bytes when the patch moves because `domain == ExternalFixed`.
        _ if domain == RelocDomain::ExternalFixed => Ok(()),
        other => Err(format!(
            "unsupported TriCore ELF relocation type 0x{other:02x} targeting movable section {domain:?}"
        )),
    }
}

fn read_u32_at(buf: &[u8], off: usize) -> Result<u32, String> {
    let slice = buf
        .get(off..off + 4)
        .ok_or_else(|| format!("relocation offset 0x{off:x} out of section bounds"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn write_u32_at(buf: &mut [u8], off: usize, word: u32) -> Result<(), String> {
    let slice = buf
        .get_mut(off..off + 4)
        .ok_or_else(|| format!("relocation offset 0x{off:x} out of section bounds"))?;
    slice.copy_from_slice(&word.to_le_bytes());
    Ok(())
}

/// Encode a 16-bit signed offset into a TriCore `BOL`-format 32-bit instruction (`lea`, `ld`, `st`).
///
/// Bit layout of `off16` inside `word[31:16]`:
/// - `off16[5:0]`   -> `word[21:16]`
/// - `off16[9:6]`   -> `word[31:28]`
/// - `off16[15:10]` -> `word[27:22]`
#[inline]
pub const fn patch_tricore_bol_off16(word: u32, off16: u16) -> u32 {
    let o = off16 as u32;
    let hi = ((o & 0x003F) << 16) | (((o >> 6) & 0x000F) << 28) | (((o >> 10) & 0x003F) << 22);
    (word & 0x0000_FFFF) | hi
}

/// Encode a 16-bit immediate into a TriCore `RLC`-format 32-bit instruction (`movh.a`, `addi`, ...).
#[inline]
pub const fn patch_tricore_rlc_imm16(word: u32, imm16: u16) -> u32 {
    (word & 0xF000_0FFF) | ((imm16 as u32) << 12)
}

/// Inverse of [`patch_tricore_bol_off16`]: extract the 16-bit offset from a `BOL` instruction.
#[inline]
pub const fn decode_tricore_bol_off16(word: u32) -> u16 {
    let b0_5 = (word >> 16) & 0x003F;
    let b6_9 = (word >> 28) & 0x000F;
    let b10_15 = (word >> 22) & 0x003F;
    (b0_5 | (b6_9 << 6) | (b10_15 << 10)) as u16
}

/// Inverse of [`patch_tricore_rlc_imm16`]: extract the 16-bit immediate from an `RLC` instruction.
#[inline]
pub const fn decode_tricore_rlc_imm16(word: u32) -> u16 {
    ((word >> 12) & 0xFFFF) as u16
}

/// Infer a relocated `CAL_CAVE` base address by decoding `CodeCave -> CalCave` relocations
/// directly from live `CODE_CAVE` machine code inside a patched firmware binary.
pub fn infer_cal_base_from_code(code_bytes: &[u8], relocs: &[StpReloc]) -> Option<u32> {
    // 1. Direct 32-bit absolute reference in `.text` / `.rodata`
    for r in relocs {
        if r.section == SectionId::CodeCave
            && r.domain == RelocDomain::CalCave
            && r.r_type == R_TRICORE_32ABS
            && let Ok(word) = read_u32_at(code_bytes, r.offset as usize)
        {
            return Some((word as i64 - r.addend_or_addr as i64) as u32);
        }
    }

    // 2. Paired HIADJ/HI + LO2/LO instruction references sharing the same `addend_or_addr`
    for hi_r in relocs {
        if hi_r.section != SectionId::CodeCave
            || hi_r.domain != RelocDomain::CalCave
            || !matches!(hi_r.r_type, R_TRICORE_HIADJ | R_TRICORE_HI)
        {
            continue;
        }
        let Ok(hi_word) = read_u32_at(code_bytes, hi_r.offset as usize) else {
            continue;
        };
        let hi16 = decode_tricore_rlc_imm16(hi_word);

        for lo_r in relocs {
            if lo_r.section != SectionId::CodeCave
                || lo_r.domain != RelocDomain::CalCave
                || lo_r.addend_or_addr != hi_r.addend_or_addr
                || !matches!(
                    lo_r.r_type,
                    R_TRICORE_LO2 | R_TRICORE_LO | R_TRICORE_16CONST
                )
            {
                continue;
            }
            let Ok(lo_word) = read_u32_at(code_bytes, lo_r.offset as usize) else {
                continue;
            };
            let lo16 = if lo_r.r_type == R_TRICORE_LO2 {
                decode_tricore_bol_off16(lo_word)
            } else {
                decode_tricore_rlc_imm16(lo_word)
            };
            let target = if hi_r.r_type == R_TRICORE_HIADJ {
                ((hi16 as u32) << 16).wrapping_add((lo16 as i16) as i32 as u32)
            } else {
                ((hi16 as u32) << 16) | (lo16 as u32)
            };
            return Some((target as i64 - hi_r.addend_or_addr as i64) as u32);
        }
    }

    None
}

/// Apply a single [`StpReloc`] to `section_bytes` relocated to `section_base`.
pub fn apply_reloc_to_buffer(
    section_bytes: &mut [u8],
    section_base: u32,
    code_base: u32,
    cal_base: Option<u32>,
    reloc: &StpReloc,
) -> Result<(), String> {
    if is_noop_tricore_reloc(reloc.r_type) {
        return Ok(());
    }

    let target = reloc.resolve_target(code_base, cal_base)?;
    let pc = section_base
        .checked_add(reloc.offset)
        .ok_or_else(|| "relocation PC overflow".to_string())?;
    let off = reloc.offset as usize;

    match reloc.r_type {
        R_TRICORE_32ABS => {
            write_u32_at(section_bytes, off, target)?;
        }
        R_TRICORE_32REL => {
            let rel = target.wrapping_sub(pc);
            write_u32_at(section_bytes, off, rel)?;
        }
        R_TRICORE_HIADJ => {
            let word = read_u32_at(section_bytes, off)?;
            let imm16 = ((target.wrapping_add(0x8000)) >> 16) as u16;
            write_u32_at(section_bytes, off, patch_tricore_rlc_imm16(word, imm16))?;
        }
        R_TRICORE_HI => {
            let word = read_u32_at(section_bytes, off)?;
            let imm16 = (target >> 16) as u16;
            write_u32_at(section_bytes, off, patch_tricore_rlc_imm16(word, imm16))?;
        }
        R_TRICORE_LO | R_TRICORE_16CONST => {
            let word = read_u32_at(section_bytes, off)?;
            let imm16 = (target & 0xFFFF) as u16;
            write_u32_at(section_bytes, off, patch_tricore_rlc_imm16(word, imm16))?;
        }
        R_TRICORE_LO2 => {
            let word = read_u32_at(section_bytes, off)?;
            let off16 = (target & 0xFFFF) as u16;
            write_u32_at(section_bytes, off, patch_tricore_bol_off16(word, off16))?;
        }
        R_TRICORE_24REL => {
            let word = read_u32_at(section_bytes, off)?;
            let delta = (target as i64) - (pc as i64);
            if (delta & 1) != 0 {
                return Err(format!(
                    "R_TRICORE_24REL target 0x{target:08x} is not halfword-aligned from 0x{pc:08x}"
                ));
            }
            let disp24 = delta >> 1;
            if !(-(1 << 23)..(1 << 23)).contains(&disp24) {
                return Err(format!(
                    "R_TRICORE_24REL displacement 0x{delta:x} out of +-16 MiB range"
                ));
            }
            let d = (disp24 as u32) & 0x00FF_FFFF;
            let patched = (word & 0x0000_00FF) | (((d >> 16) & 0xFF) << 8) | ((d & 0xFFFF) << 16);
            write_u32_at(section_bytes, off, patched)?;
        }
        R_TRICORE_24ABS => {
            let word = read_u32_at(section_bytes, off)?;
            if (target & 1) != 0 || (target & 0x0FE0_0000) != 0 {
                return Err(format!(
                    "R_TRICORE_24ABS target 0x{target:08x} out of absolute 24-bit segment window"
                ));
            }
            let d = ((target >> 28) << 20) | ((target >> 1) & 0x000F_FFFF);
            let patched = (word & 0x0000_00FF) | (((d >> 16) & 0xFF) << 8) | ((d & 0xFFFF) << 16);
            write_u32_at(section_bytes, off, patched)?;
        }
        R_TRICORE_15REL => {
            let word = read_u32_at(section_bytes, off)?;
            let delta = (target as i64) - (pc as i64);
            if (delta & 1) != 0 {
                return Err(format!(
                    "R_TRICORE_15REL target 0x{target:08x} is not halfword-aligned from 0x{pc:08x}"
                ));
            }
            let disp15 = delta >> 1;
            if !(-(1 << 14)..(1 << 14)).contains(&disp15) {
                return Err(format!(
                    "R_TRICORE_15REL displacement 0x{delta:x} out of +-32 KiB range"
                ));
            }
            let d = ((disp15 as u32) & 0x7FFF) << 16;
            let patched = (word & 0x8000_FFFF) | d;
            write_u32_at(section_bytes, off, patched)?;
        }
        // Pre-linked fixed external relocation (e.g. R_TRICORE_18ABS to fixed DSPR/SFR):
        // bytes were already resolved by `tricore-elf-ld` and do not depend on cave base.
        _ if reloc.domain == RelocDomain::ExternalFixed => {}
        other => {
            return Err(format!(
                "unsupported TriCore relocation type 0x{other:02x} at offset 0x{off:x}"
            ));
        }
    }
    Ok(())
}

/// Relocate `.text` and `.cal_cave` buffers in-place for newly assigned `code_base` / `cal_base`.
pub fn relocate_sections(
    code_bytes: &mut [u8],
    code_base: u32,
    mut cal_bytes: Option<&mut [u8]>,
    cal_base: Option<u32>,
    relocs: &[StpReloc],
) -> Result<(), String> {
    for reloc in relocs {
        match reloc.section {
            SectionId::CodeCave => {
                apply_reloc_to_buffer(code_bytes, code_base, code_base, cal_base, reloc)?;
            }
            SectionId::CalCave => {
                let c_base = cal_base.ok_or_else(|| {
                    "relocation patches CAL_CAVE, but no CAL_CAVE was allocated".to_string()
                })?;
                let c_buf = cal_bytes.as_deref_mut().ok_or_else(|| {
                    "relocation patches CAL_CAVE, but CAL_CAVE payload is empty".to_string()
                })?;
                apply_reloc_to_buffer(c_buf, c_base, code_base, cal_base, reloc)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_tricore_ld_relocation_matches_byte_for_byte() {
        // Exact machine code emitted by `tricore-elf-gcc -mcpu=tc1791 -Os -Wl,-q`
        // at CODE_CAVE = 0x80131100, CAL_CAVE = 0x8087CC00:
        let mut code: Vec<u8> = vec![
            0x8f, 0x34, 0x00, 0x41, 0x91, 0x80, 0x08, 0x28, 0x8f, 0x24, 0x00, 0x20, 0xd9, 0x22,
            0xcc, 0x0c, 0x01, 0x22, 0x00, 0x36, 0x91, 0x80, 0x08, 0x28, 0x06, 0x14, 0xd9, 0x22,
            0xc4, 0x0c, 0x01, 0x24, 0x00, 0x26, 0x54, 0x33, 0xb9, 0x22, 0x00, 0x00, 0x42, 0x32,
            0x00, 0x90, 0x6d, 0xff, 0xea, 0xff, 0x91, 0x40, 0x00, 0x2d, 0xd9, 0x23, 0x00, 0x0f,
            0x54, 0x33, 0x0b, 0x32, 0x00, 0x40, 0x59, 0x24, 0x00, 0x0f, 0xed, 0x84, 0x93, 0x2a,
            0x00, 0x90,
        ];
        let mut cal: Vec<u8> = vec![
            0x2c, 0x11, 0x13, 0x80, 0x64, 0x00, 0xc8, 0x00, 0x2c, 0x01, 0x90, 0x01,
        ];

        // Exact output from `tricore-elf-gcc` when re-linked at
        // CODE_CAVE = 0x80134560, CAL_CAVE = 0x8087D400:
        let expected_code: Vec<u8> = vec![
            0x8f, 0x34, 0x00, 0x41, 0x91, 0x80, 0x08, 0x28, 0x8f, 0x24, 0x00, 0x20, 0xd9, 0x22,
            0x4c, 0x0d, 0x01, 0x22, 0x00, 0x36, 0x91, 0x80, 0x08, 0x28, 0x06, 0x14, 0xd9, 0x22,
            0x44, 0x0d, 0x01, 0x24, 0x00, 0x26, 0x54, 0x33, 0xb9, 0x22, 0x00, 0x00, 0x42, 0x32,
            0x00, 0x90, 0x6d, 0xff, 0xea, 0xff, 0x91, 0x40, 0x00, 0x2d, 0xd9, 0x23, 0x00, 0x0f,
            0x54, 0x33, 0x0b, 0x32, 0x00, 0x40, 0x59, 0x24, 0x00, 0x0f, 0xed, 0x84, 0x93, 0x2a,
            0x00, 0x90,
        ];
        let expected_cal: Vec<u8> = vec![
            0x8c, 0x45, 0x13, 0x80, 0x64, 0x00, 0xc8, 0x00, 0x2c, 0x01, 0x90, 0x01,
        ];

        let relocs = vec![
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_HIADJ,
                domain: RelocDomain::CalCave,
                offset: 0x04,
                addend_or_addr: 0x0c,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_LO2,
                domain: RelocDomain::CalCave,
                offset: 0x0c,
                addend_or_addr: 0x0c,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_HIADJ,
                domain: RelocDomain::CalCave,
                offset: 0x14,
                addend_or_addr: 0x04,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_LO2,
                domain: RelocDomain::CalCave,
                offset: 0x1a,
                addend_or_addr: 0x04,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_24REL,
                domain: RelocDomain::CodeCave,
                offset: 0x2c,
                addend_or_addr: 0x00,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_HIADJ,
                domain: RelocDomain::ExternalFixed,
                offset: 0x30,
                addend_or_addr: 0xD003_F000u32 as i32,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_LO2,
                domain: RelocDomain::ExternalFixed,
                offset: 0x34,
                addend_or_addr: 0xD003_F000u32 as i32,
            },
            StpReloc {
                section: SectionId::CodeCave,
                r_type: R_TRICORE_LO2,
                domain: RelocDomain::ExternalFixed,
                offset: 0x3e,
                addend_or_addr: 0xD003_F000u32 as i32,
            },
            StpReloc {
                section: SectionId::CalCave,
                r_type: R_TRICORE_32ABS,
                domain: RelocDomain::CodeCave,
                offset: 0x00,
                addend_or_addr: 0x2c,
            },
        ];

        relocate_sections(
            &mut code,
            0x8013_4560,
            Some(&mut cal),
            Some(0x8087_D400),
            &relocs,
        )
        .unwrap();

        assert_eq!(code, expected_code);
        assert_eq!(cal, expected_cal);
    }

    #[test]
    fn encodes_24abs_calla_matching_swg_disasm() {
        // `calla 0x80085526` -> ed 84 93 2a
        let mut buf = [0xed, 0x00, 0x00, 0x00];
        let reloc = StpReloc {
            section: SectionId::CodeCave,
            r_type: R_TRICORE_24ABS,
            domain: RelocDomain::CodeCave,
            offset: 0,
            addend_or_addr: 0x0008_5526,
        };
        apply_reloc_to_buffer(&mut buf, 0x8013_1100, 0x8000_0000, None, &reloc).unwrap();
        assert_eq!(buf, [0xed, 0x84, 0x93, 0x2a]);
    }
}
