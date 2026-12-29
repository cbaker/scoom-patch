//! Minimal zero-dependency 32-bit little-endian TriCore ELF (`elf32-tricore`) parser.
//!
//! Extracts `.text` (`CODE_CAVE`), `.cal_cave` (`CAL_CAVE`), symbol tables, and
//! `.rela.text` / `.rela.cal_cave` relocation records preserved via `-Wl,-q` (`--emit-relocs`).

use std::collections::HashMap;
use std::path::Path;

use crate::reloc::{
    R_TRICORE_15REL, R_TRICORE_24REL, R_TRICORE_32REL, RelocDomain, SectionId, StpReloc,
    is_noop_tricore_reloc, validate_supported_reloc,
};

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";
const ELFCLASS32: u8 = 1;
const ELFDATA2LSB: u8 = 1;
const ET_REL: u16 = 1;
const ET_EXEC: u16 = 2;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;

const SHF_ALLOC: u32 = 0x2;

const STT_NOTYPE: u8 = 0;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;

#[derive(Debug, Clone)]
pub struct ElfSectionData {
    pub shndx: u16,
    pub vma: u32,
    pub align: u32,
    pub bytes: Vec<u8>,
}

/// An exported symbol inside `.text` or `.cal_cave` (used for symbolic hooks and cal maps).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportedSymbol {
    pub name: String,
    pub section: SectionId,
    pub offset: u32,
    pub size: u32,
}

#[derive(Debug, Clone)]
pub struct ParsedPatchElf {
    pub code: Option<ElfSectionData>,
    pub cal: Option<ElfSectionData>,
    pub relocs: Vec<StpReloc>,
    /// All named symbols mapped to their linked VMA (compatible with `nm` lookups).
    pub symbols_by_name: HashMap<String, u32>,
    /// Clean exported symbols inside `.text` and `.cal_cave` (excluding `__*` / `*_end`).
    pub exported_symbols: Vec<ExportedSymbol>,
}

#[derive(Debug, Clone, Copy)]
struct RawShdr {
    name_off: u32,
    sh_type: u32,
    sh_flags: u32,
    sh_addr: u32,
    sh_offset: u32,
    sh_size: u32,
    sh_link: u32,
    sh_info: u32,
    sh_addralign: u32,
    sh_entsize: u32,
}

#[derive(Debug, Clone)]
struct RawSym {
    name: String,
    st_value: u32,
    st_size: u32,
    st_info: u8,
    st_shndx: u16,
}

fn read_u16_le(data: &[u8], off: usize) -> Result<u16, String> {
    let s = data
        .get(off..off + 2)
        .ok_or_else(|| format!("truncated ELF at 0x{off:x}"))?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(data: &[u8], off: usize) -> Result<u32, String> {
    let s = data
        .get(off..off + 4)
        .ok_or_else(|| format!("truncated ELF at 0x{off:x}"))?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_i32_le(data: &[u8], off: usize) -> Result<i32, String> {
    Ok(read_u32_le(data, off)? as i32)
}

fn read_cstr(strtab: &[u8], off: usize) -> Result<String, String> {
    if off >= strtab.len() {
        return Err(format!("ELF string offset 0x{off:x} out of bounds"));
    }
    let tail = &strtab[off..];
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    Ok(String::from_utf8_lossy(&tail[..end]).into_owned())
}

fn slice_section<'a>(data: &'a [u8], sh: &RawShdr) -> Result<&'a [u8], String> {
    let start = sh.sh_offset as usize;
    let end = start
        .checked_add(sh.sh_size as usize)
        .ok_or_else(|| "ELF section offset overflow".to_string())?;
    data.get(start..end)
        .ok_or_else(|| format!("ELF section [0x{start:x}..0x{end:x}) truncated"))
}

pub fn load_patch_elf(path: &Path) -> Result<ParsedPatchElf, String> {
    let data =
        std::fs::read(path).map_err(|e| format!("failed to read ELF {}: {e}", path.display()))?;
    parse_patch_elf(&data)
}

pub fn parse_patch_elf(data: &[u8]) -> Result<ParsedPatchElf, String> {
    if data.len() < 52 || &data[0..4] != ELF_MAGIC {
        return Err("not a valid ELF file".into());
    }
    if data[4] != ELFCLASS32 || data[5] != ELFDATA2LSB {
        return Err("expected 32-bit little-endian ELF (ELF32 LE)".into());
    }

    let e_type = read_u16_le(data, 16)?;
    if e_type != ET_EXEC && e_type != ET_REL {
        return Err(format!(
            "unsupported ELF e_type {e_type} (expected ET_REL or ET_EXEC)"
        ));
    }

    let e_shoff = read_u32_le(data, 32)? as usize;
    let e_shentsize = read_u16_le(data, 46)? as usize;
    let e_shnum = read_u16_le(data, 48)? as usize;
    let e_shstrndx = read_u16_le(data, 50)? as usize;

    if e_shnum == 0 || e_shentsize < 40 {
        return Err("ELF file has no valid section header table".into());
    }
    if e_shstrndx >= e_shnum {
        return Err("ELF e_shstrndx out of bounds".into());
    }

    let mut shdrs = Vec::with_capacity(e_shnum);
    for i in 0..e_shnum {
        let base = e_shoff + i * e_shentsize;
        shdrs.push(RawShdr {
            name_off: read_u32_le(data, base)?,
            sh_type: read_u32_le(data, base + 4)?,
            sh_flags: read_u32_le(data, base + 8)?,
            sh_addr: read_u32_le(data, base + 12)?,
            sh_offset: read_u32_le(data, base + 16)?,
            sh_size: read_u32_le(data, base + 20)?,
            sh_link: read_u32_le(data, base + 24)?,
            sh_info: read_u32_le(data, base + 28)?,
            sh_addralign: read_u32_le(data, base + 32)?,
            sh_entsize: read_u32_le(data, base + 36)?,
        });
    }

    let shstrtab = slice_section(data, &shdrs[e_shstrndx])?;
    let mut sec_names = Vec::with_capacity(e_shnum);
    for sh in &shdrs {
        sec_names.push(read_cstr(shstrtab, sh.name_off as usize)?);
    }

    let mut code: Option<ElfSectionData> = None;
    let mut cal: Option<ElfSectionData> = None;
    let mut symtab_idx: Option<usize> = None;

    for (idx, (sh, name)) in shdrs.iter().zip(sec_names.iter()).enumerate() {
        if sh.sh_type == SHT_SYMTAB {
            symtab_idx = Some(idx);
        }
        if (sh.sh_flags & SHF_ALLOC) != 0 && sh.sh_type == SHT_NOBITS && sh.sh_size > 0 {
            crate::cave::validate_patch_ram(sh.sh_addr, sh.sh_size)
                .map_err(|e| format!("ELF section '{name}': {e}"))?;
        }
        if (sh.sh_flags & SHF_ALLOC) != 0 && sh.sh_type == SHT_PROGBITS {
            match name.as_str() {
                ".text" => {
                    let bytes = if sh.sh_size > 0 {
                        slice_section(data, sh)?.to_vec()
                    } else {
                        Vec::new()
                    };
                    code = Some(ElfSectionData {
                        shndx: idx as u16,
                        vma: sh.sh_addr,
                        align: sh.sh_addralign.max(4),
                        bytes,
                    });
                }
                ".cal_cave" => {
                    let bytes = if sh.sh_size > 0 {
                        slice_section(data, sh)?.to_vec()
                    } else {
                        Vec::new()
                    };
                    cal = Some(ElfSectionData {
                        shndx: idx as u16,
                        vma: sh.sh_addr,
                        align: sh.sh_addralign.max(4),
                        bytes,
                    });
                }
                ".data" if sh.sh_size > 0 => {
                    return Err(format!(
                        "ELF contains non-empty initialized '.data' ({} bytes); \
                         Simos 18 flash patches have no C startup copy routine \
                         (use const/.rodata, .cal_cave, or uninitialized .patch_ram)",
                        sh.sh_size
                    ));
                }
                other if sh.sh_size > 0 => {
                    return Err(format!(
                        "ELF contains unexpected loadable section '{other}' ({} bytes @ 0x{:08x}); \
                         ensure it is merged into .text or .cal_cave in the linker script",
                        sh.sh_size, sh.sh_addr
                    ));
                }
                _ => {}
            }
        }
    }

    // Parse symbol table
    let mut raw_syms = Vec::new();
    let mut symbols_by_name = HashMap::new();
    let mut exported_symbols = Vec::new();

    if let Some(s_idx) = symtab_idx {
        let sym_sh = &shdrs[s_idx];
        let str_idx = sym_sh.sh_link as usize;
        if str_idx >= shdrs.len() || shdrs[str_idx].sh_type != SHT_STRTAB {
            return Err("ELF .symtab has invalid .strtab link".into());
        }
        let strtab = slice_section(data, &shdrs[str_idx])?;
        let sym_bytes = slice_section(data, sym_sh)?;
        let entsize = (sym_sh.sh_entsize as usize).max(16);
        let count = sym_bytes.len() / entsize;

        for i in 0..count {
            let base = i * entsize;
            let st_name = read_u32_le(sym_bytes, base)? as usize;
            let st_value = read_u32_le(sym_bytes, base + 4)?;
            let st_size = read_u32_le(sym_bytes, base + 8)?;
            let st_info = sym_bytes[base + 12];
            let st_shndx = read_u16_le(sym_bytes, base + 14)?;
            let name = read_cstr(strtab, st_name)?;

            if !name.is_empty() {
                symbols_by_name.insert(name.clone(), st_value);

                let st_type = st_info & 0x0F;
                let is_clean_sym = !name.starts_with("__")
                    && !name.starts_with('.')
                    && !name.ends_with("_end")
                    && matches!(st_type, STT_NOTYPE | STT_OBJECT | STT_FUNC);

                if is_clean_sym {
                    if let Some(c) = &code
                        && st_shndx == c.shndx
                        && st_value >= c.vma
                        && st_value <= c.vma + c.bytes.len() as u32
                    {
                        exported_symbols.push(ExportedSymbol {
                            name: name.clone(),
                            section: SectionId::CodeCave,
                            offset: st_value - c.vma,
                            size: st_size,
                        });
                    } else if let Some(c) = &cal
                        && st_shndx == c.shndx
                        && st_value >= c.vma
                        && st_value <= c.vma + c.bytes.len() as u32
                    {
                        exported_symbols.push(ExportedSymbol {
                            name: name.clone(),
                            section: SectionId::CalCave,
                            offset: st_value - c.vma,
                            size: st_size,
                        });
                    }
                }
            }

            raw_syms.push(RawSym {
                name,
                st_value,
                st_size,
                st_info,
                st_shndx,
            });
        }
    }

    exported_symbols.sort_by(|a, b| {
        (a.section as u8)
            .cmp(&(b.section as u8))
            .then_with(|| a.offset.cmp(&b.offset))
            .then_with(|| a.name.cmp(&b.name))
    });

    // Parse `.rela.text` and `.rela.cal_cave`
    let mut relocs = Vec::new();
    for sh in &shdrs {
        if sh.sh_type != SHT_RELA || sh.sh_size == 0 {
            continue;
        }
        let target_shndx = sh.sh_info as u16;
        let (sec_id, sec_data) = if let Some(c) = &code
            && c.shndx == target_shndx
        {
            (SectionId::CodeCave, c)
        } else if let Some(c) = &cal
            && c.shndx == target_shndx
        {
            (SectionId::CalCave, c)
        } else {
            continue;
        };

        if sec_data.bytes.is_empty() {
            continue;
        }

        let rela_bytes = slice_section(data, sh)?;
        let entsize = (sh.sh_entsize as usize).max(12);
        let count = rela_bytes.len() / entsize;

        for i in 0..count {
            let base = i * entsize;
            let r_offset = read_u32_le(rela_bytes, base)?;
            let r_info = read_u32_le(rela_bytes, base + 4)?;
            let r_addend = read_i32_le(rela_bytes, base + 8)?;

            let sym_idx = (r_info >> 8) as usize;
            let r_type = (r_info & 0xFF) as u8;
            if is_noop_tricore_reloc(r_type) {
                continue;
            }

            // In ET_EXEC (`ld -q`), `r_offset` is a VMA; in ET_REL, it is section-relative.
            let patch_offset = if e_type == ET_EXEC {
                r_offset.checked_sub(sec_data.vma).ok_or_else(|| {
                    format!(
                        "relocation VMA 0x{r_offset:08x} precedes {} base 0x{:08x}",
                        sec_id.label(),
                        sec_data.vma
                    )
                })?
            } else {
                r_offset
            };

            if (patch_offset as usize) + 4 > sec_data.bytes.len() {
                return Err(format!(
                    "relocation offset 0x{patch_offset:x} exceeds {} size (0x{:x})",
                    sec_id.label(),
                    sec_data.bytes.len()
                ));
            }

            let sym = raw_syms.get(sym_idx).ok_or_else(|| {
                format!(
                    "relocation symbol index {sym_idx} out of bounds ({} symbols)",
                    raw_syms.len()
                )
            })?;
            let _ = (&sym.name, sym.st_size, sym.st_info);

            // In ET_EXEC (`ld -q`), `sym.st_value` is the linked VMA; in ET_REL, it is
            // section-relative (or 0 for STT_SECTION). Note that `tricore-elf-as` encodes
            // intra-section local-label PC-relative branches (`jnz`, `jeq`, `j`) with
            // `sym_idx == 0` (`SHN_UNDEF`) and `r_addend = target_pc - reloc_pc`.
            let (domain, addend_or_addr) = if sym_idx == 0
                && sym.st_shndx == 0
                && matches!(r_type, R_TRICORE_15REL | R_TRICORE_24REL | R_TRICORE_32REL)
            {
                let same_domain = match sec_id {
                    SectionId::CodeCave => RelocDomain::CodeCave,
                    SectionId::CalCave => RelocDomain::CalCave,
                };
                (same_domain, (patch_offset as i64 + r_addend as i64) as i32)
            } else if let Some(c) = &code
                && sym.st_shndx == c.shndx
            {
                let sym_sec_off = if e_type == ET_EXEC {
                    sym.st_value as i64 - c.vma as i64
                } else {
                    sym.st_value as i64
                };
                (
                    RelocDomain::CodeCave,
                    (sym_sec_off + r_addend as i64) as i32,
                )
            } else if let Some(c) = &cal
                && sym.st_shndx == c.shndx
            {
                let sym_sec_off = if e_type == ET_EXEC {
                    sym.st_value as i64 - c.vma as i64
                } else {
                    sym.st_value as i64
                };
                (RelocDomain::CalCave, (sym_sec_off + r_addend as i64) as i32)
            } else {
                let raw_addr = (sym.st_value as i64 + r_addend as i64) as u32;
                (RelocDomain::ExternalFixed, raw_addr as i32)
            };

            validate_supported_reloc(r_type, domain)?;
            relocs.push(StpReloc {
                section: sec_id,
                r_type,
                domain,
                offset: patch_offset,
                addend_or_addr,
            });
        }
    }

    Ok(ParsedPatchElf {
        code,
        cal,
        relocs,
        symbols_by_name,
        exported_symbols,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_swg_elf_if_present() {
        let p = Path::new("../../build/swg/swg.elf");
        if !p.is_file() {
            return;
        }
        let parsed = load_patch_elf(p).unwrap();
        let code = parsed.code.expect("swg.elf should have .text");
        assert_eq!(code.bytes.len(), 32);
        assert!(parsed.symbols_by_name.contains_key("scoom_swg_axis1"));
        assert!(parsed.symbols_by_name.contains_key("scoom_swg_axis2"));
        assert!(
            parsed
                .exported_symbols
                .iter()
                .any(|s| s.name == "scoom_swg_axis1" && s.offset == 0)
        );
        assert!(
            parsed
                .exported_symbols
                .iter()
                .any(|s| s.name == "scoom_swg_axis2" && s.offset == 0x10)
        );
    }

    #[test]
    fn parses_real_multimap_elf_and_local_pcrel_relocs_if_present() {
        let p = Path::new("../../build/multimap/multimap.elf");
        if !p.is_file() {
            return;
        }
        let parsed = load_patch_elf(p).unwrap();
        let code = parsed.code.expect("multimap.elf should have .text");
        let cal = parsed.cal.expect("multimap.elf should have .cal_cave");
        assert!(!code.bytes.is_empty());
        let cal_len = cal.bytes.len();
        assert!(
            matches!(cal_len, 1896 | 1928),
            "unexpected multimap.elf .cal_cave size: {cal_len} (expected 1896 for S50 or 1928 for A05)"
        );
        assert!(parsed.exported_symbols.iter().any(|s| {
            s.name == "MULTIMAP_CAL" && s.section == SectionId::CalCave && s.size == cal_len as u32
        }));
        // Every 15-bit PC-relative branch relocation must resolve inside CodeCave (never ExternalFixed 0x0).
        for r in &parsed.relocs {
            if r.r_type == R_TRICORE_15REL {
                assert_eq!(r.domain, RelocDomain::CodeCave);
                assert!(
                    r.addend_or_addr >= 0 && (r.addend_or_addr as usize) <= code.bytes.len(),
                    "out-of-bounds local branch target: {r:?}"
                );
            }
        }
    }

    fn build_synthetic_nobits_elf(ram_addr: u32, ram_size: u32) -> Vec<u8> {
        let shstrtab = b"\0.patch_ram\0.shstrtab\0";
        let ehdr_size = 52u32;
        let shdr_size = 40u32;
        let shnum = 3u16; // NULL, .patch_ram, .shstrtab
        let shstrtab_off = ehdr_size;
        let shoff = ((shstrtab_off as usize + shstrtab.len()) + 3) & !3;

        let mut buf = vec![0u8; shoff + (shnum as usize) * (shdr_size as usize)];
        // ELF32 LE header
        buf[0..4].copy_from_slice(ELF_MAGIC);
        buf[4] = ELFCLASS32;
        buf[5] = ELFDATA2LSB;
        buf[6] = 1; // EV_CURRENT
        buf[16..18].copy_from_slice(&ET_EXEC.to_le_bytes());
        buf[32..36].copy_from_slice(&(shoff as u32).to_le_bytes());
        buf[40..42].copy_from_slice(&(ehdr_size as u16).to_le_bytes());
        buf[46..48].copy_from_slice(&(shdr_size as u16).to_le_bytes());
        buf[48..50].copy_from_slice(&shnum.to_le_bytes());
        buf[50..52].copy_from_slice(&2u16.to_le_bytes()); // e_shstrndx

        // .shstrtab bytes
        buf[shstrtab_off as usize..shstrtab_off as usize + shstrtab.len()]
            .copy_from_slice(shstrtab);

        let write_shdr = |out: &mut [u8],
                          idx: usize,
                          name: u32,
                          ty: u32,
                          flags: u32,
                          addr: u32,
                          off: u32,
                          size: u32| {
            let b = shoff + idx * (shdr_size as usize);
            out[b..b + 4].copy_from_slice(&name.to_le_bytes());
            out[b + 4..b + 8].copy_from_slice(&ty.to_le_bytes());
            out[b + 8..b + 12].copy_from_slice(&flags.to_le_bytes());
            out[b + 12..b + 16].copy_from_slice(&addr.to_le_bytes());
            out[b + 16..b + 20].copy_from_slice(&off.to_le_bytes());
            out[b + 20..b + 24].copy_from_slice(&size.to_le_bytes());
        };

        // Section 1: .patch_ram (SHT_NOBITS | SHF_ALLOC)
        write_shdr(&mut buf, 1, 1, SHT_NOBITS, SHF_ALLOC, ram_addr, 0, ram_size);
        // Section 2: .shstrtab (SHT_STRTAB)
        write_shdr(
            &mut buf,
            2,
            12,
            SHT_STRTAB,
            0,
            0,
            shstrtab_off,
            shstrtab.len() as u32,
        );
        buf
    }

    #[test]
    fn rejects_nobits_section_in_reserved_hsl_ram() {
        let bad = build_synthetic_nobits_elf(0xB001_E700, 0x100);
        let err = parse_patch_elf(&bad).unwrap_err();
        assert!(err.contains(".patch_ram"), "got: {err}");
        assert!(err.contains("SIMOSTOOLS_VW_FLASH_HSL"), "got: {err}");

        let ok = build_synthetic_nobits_elf(0xD000_F900, 0x300);
        assert!(parse_patch_elf(&ok).is_ok());
    }
}
