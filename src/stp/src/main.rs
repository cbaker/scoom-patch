//! `stp` — Scoom Patch (`.stp`) packer, inspector, cave finder, and Simos 18 firmware injector.
//!
//! Subcommands:
//!   stp find-cave [<patch.json>] [--stock <stock.bin>] [--sw-id <id>] [--avoid <patch.stp> ...]
//!                                [--emit-ld <out.ld>] [--include-ld <sections.ld>] [--json]
//!   stp pack      <patch.json> [--elf <patch.elf>] [--code-bin <file>] [--cal-bin <file>]
//!                              [--symbols <nm.sym>] [--stock <stock.bin>] -o <out.stp>
//!                              [--out-bin <patched.bin>] [--emit-cal-map <cal.json>]
//!                              [--emit-xdf <out.xdf>] [--emit-xml <out.xml>] [--no-xdf] [--v1] [--force]
//!   stp inject    <patch.stp> [more.stp ...] [--stock <stock.bin>] -o <out.bin>
//!                              [--emit-cal-map <cal.json>] [--emit-xdf <out.xdf>] [--emit-xml <out.xml>]
//!                              [--no-xdf] [--emit-sym <out.sym>] [--no-reloc] [--force]
//!   stp check     <patch.stp> [more.stp ...] --bin <firmware.bin>
//!   stp remove    <patch.stp> [more.stp ...] --bin <firmware.bin> -o <out.bin> [--force]
//!   stp inspect   <patch.stp> [--stock <stock.bin>]
//!   stp create    <modified.bin> [--stock <stock.bin>] --name <name> --sw-id <id> -o <out.stp>

mod caldef;
mod cave;
mod elf;
mod format;
mod manifest;
mod reloc;
mod xdf;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use caldef::{CalAxisSpec, CalDef};
use cave::{
    CaveAllocator, CaveKind, DEFAULT_PATCH_RAM_LENGTH, DEFAULT_PATCH_RAM_ORIGIN, ScanConfig,
    format_memory_ld,
};
use elf::{ExportedSymbol, ParsedPatchElf, load_patch_elf};
use format::{
    HunkKind, STP_VERSION_V1, STP_VERSION_V2, StpCaveMeta, StpHunk, StpPatch, StpRelocMeta,
    StpSymbolicHook, decode_tricore_hook, encode_tricore_hook, file_offset_to_simos18_addr,
    simos18_addr_to_file_offset,
};
use manifest::{
    AxisSpecManifest, CalDefManifest, CavePolicy, PatchManifest, RamSpec, load_manifest,
    parse_nm_symbols,
};
use reloc::{RelocDomain, SectionId, infer_cal_base_from_code, relocate_sections};
use xdf::{ExportPatchPlacement, ExportPlacedSymbol, generate_patch_xml, generate_tunerpro_xdf};

const DEFAULT_STOCK: &str = "firmware/stock/5G0906259L__0002.bin";

fn usage() {
    eprintln!(
        "\
stp — Scoom Patch (.stp) packer, inspector, cave finder, and Simos 18 firmware injector

USAGE:
    stp find-cave [<patch.json>] [--stock <stock.bin>] [--sw-id <id>]
                  [--avoid <patch.stp> ...] [--emit-ld <out.ld>] [--include-ld <sections.ld>] [--json]

    stp pack <patch.json> [--elf <patch.elf>] [--code-bin <bin>] [--cal-bin <bin>] [--symbols <sym>]
             [--stock <stock.bin>] -o <out.stp> [--out-bin <patched.bin>]
             [--emit-cal-map <cal.json>] [--emit-xdf <out.xdf>] [--emit-xml <out.xml>] [--no-xdf]
             [--v1] [--force]

    stp inject <patch.stp> [patch2.stp ...] [--stock <stock.bin>] -o <out.bin>
               [--emit-cal-map <cal.json>] [--emit-xdf <out.xdf>] [--emit-xml <out.xml>] [--no-xdf]
               [--emit-sym <out.sym>] [--no-reloc] [--force]

    stp check <patch.stp> [patch2.stp ...] --bin <firmware.bin>

    stp remove <patch.stp> [patch2.stp ...] --bin <firmware.bin> -o <out.bin> [--force]

    stp inspect <patch.stp> [--stock <stock.bin>]

    stp create <modified.bin> [--stock <stock.bin>] --name <name> --sw-id <id> -o <out.stp>
"
    );
}

fn fmt_hex(bytes: &[u8], max: usize) -> String {
    let shown = bytes.len().min(max);
    let mut s = bytes[..shown]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    if bytes.len() > max {
        s.push_str(&format!(" ... ({}B)", bytes.len()));
    }
    s
}

fn next_arg(args: &[String], i: &mut usize, flag: &str) -> Result<String, String> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

#[derive(Debug, Clone)]
struct PlacedSymbol {
    patch_name: String,
    name: String,
    section: SectionId,
    address: u32,
    file_offset: u32,
    size: u32,
}

#[derive(Debug, Clone)]
struct PatchPlacement {
    patch_name: String,
    sw_id: String,
    code_cave: Option<(u32, u32, bool)>, // (addr, len, relocated_from_default)
    cal_cave: Option<(u32, u32, bool)>,
    symbols: Vec<PlacedSymbol>,
    cal_defs: Vec<CalDef>,
}

impl PatchPlacement {
    fn to_export(&self) -> ExportPatchPlacement {
        ExportPatchPlacement {
            patch_name: self.patch_name.clone(),
            sw_id: self.sw_id.clone(),
            code_cave: self.code_cave,
            cal_cave: self.cal_cave,
            symbols: self
                .symbols
                .iter()
                .map(|s| ExportPlacedSymbol {
                    name: s.name.clone(),
                    section: s.section,
                    address: s.address,
                    file_offset: s.file_offset,
                    size: s.size,
                })
                .collect(),
            cal_defs: self.cal_defs.clone(),
        }
    }
}

fn write_xdf_file(
    path: &Path,
    placements: &[PatchPlacement],
    target_size: u32,
) -> Result<(), String> {
    let exports: Vec<ExportPatchPlacement> =
        placements.iter().map(PatchPlacement::to_export).collect();
    let xml = generate_tunerpro_xdf(&exports, target_size)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, xml).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

fn write_xml_file(
    path: &Path,
    placements: &[PatchPlacement],
    target_size: u32,
) -> Result<(), String> {
    let exports: Vec<ExportPatchPlacement> =
        placements.iter().map(PatchPlacement::to_export).collect();
    let xml = generate_patch_xml(&exports, target_size)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, xml).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

fn default_xdf_path_for_bin(out_bin: &Path) -> PathBuf {
    out_bin.with_extension("xdf")
}

fn resolve_cal_symbol_offset(
    sym_name: &str,
    cal_base: u32,
    cal_len: u32,
    parsed_elf: Option<&ParsedPatchElf>,
    symbols: &HashMap<String, u32>,
) -> Result<u32, String> {
    if let Some(elf) = parsed_elf
        && let Some(exp) = elf
            .exported_symbols
            .iter()
            .find(|s| s.section == SectionId::CalCave && s.name == sym_name)
    {
        return Ok(exp.offset);
    }
    let addr = symbols
        .get(sym_name)
        .copied()
        .ok_or_else(|| format!("cal_def symbol '{sym_name}' not found in CAL_CAVE symbol table"))?;
    if addr < cal_base || addr >= cal_base + cal_len {
        return Err(format!(
            "cal_def symbol '{sym_name}' @ 0x{addr:08x} is outside CAL_CAVE 0x{cal_base:08x}..0x{:08x}",
            cal_base + cal_len
        ));
    }
    Ok(addr - cal_base)
}

fn resolve_manifest_cal_defs(
    manifest_defs: &[CalDefManifest],
    cal_base: Option<u32>,
    cal_len: u32,
    parsed_elf: Option<&ParsedPatchElf>,
    symbols: &HashMap<String, u32>,
) -> Result<Vec<CalDef>, String> {
    if manifest_defs.is_empty() {
        return Ok(Vec::new());
    }

    // Pass 1: resolve every entry's base offset within CAL_CAVE (or absolute OEM TC1791 flash
    // address >= 0x8000_0000) and index entries by optional `id`.
    let mut resolved_offsets = Vec::with_capacity(manifest_defs.len());
    let mut by_id: HashMap<&str, (usize, u32)> = HashMap::new();
    for (idx, d) in manifest_defs.iter().enumerate() {
        let byte_len = d.rows as u32 * d.cols as u32 * d.data_type.byte_size();
        let cal_offset = if let Some(fixed_addr) = d.address {
            let addr = fixed_addr
                .checked_add(d.offset)
                .ok_or_else(|| format!("cal_def '{}' address overflow", d.name))?;
            if addr < 0x8000_0000 {
                return Err(format!(
                    "cal_def '{}' address 0x{addr:08X} must be a TC1791 flash address (>= 0x80000000)",
                    d.name
                ));
            }
            simos18_addr_to_file_offset(addr)
                .map_err(|e| format!("cal_def '{}' address 0x{addr:08X}: {e}", d.name))?;
            let end_addr = addr
                .checked_add(byte_len.saturating_sub(1))
                .ok_or_else(|| format!("cal_def '{}' end address overflow", d.name))?;
            simos18_addr_to_file_offset(end_addr)
                .map_err(|e| format!("cal_def '{}' end address 0x{end_addr:08X}: {e}", d.name))?;
            addr
        } else {
            let cal_base = cal_base.ok_or_else(|| {
                format!(
                    "cal_def '{}' requires a non-empty CAL_CAVE or an explicit OEM 'address'",
                    d.name
                )
            })?;
            let sym_off = match &d.symbol {
                Some(sym) => {
                    resolve_cal_symbol_offset(sym, cal_base, cal_len, parsed_elf, symbols)?
                }
                None => 0,
            };
            let rel_offset = sym_off
                .checked_add(d.offset)
                .ok_or_else(|| format!("cal_def '{}' offset overflow", d.name))?;
            if rel_offset + byte_len > cal_len {
                return Err(format!(
                    "cal_def '{}' (offset 0x{rel_offset:x}, {byte_len}B) exceeds CAL_CAVE size ({cal_len}B)",
                    d.name
                ));
            }
            rel_offset
        };
        if let Some(id) = &d.id
            && by_id.insert(id.as_str(), (idx, cal_offset)).is_some()
        {
            return Err(format!("duplicate cal_def id '{id}'"));
        }
        resolved_offsets.push(cal_offset);
    }

    // Pass 2: resolve x_axis / y_axis specs (inline or `ref`)
    let resolve_axis_spec = |ax_spec: &AxisSpecManifest,
                             expected_count: u16,
                             parent_name: &str,
                             axis_label: &str|
     -> Result<CalAxisSpec, String> {
        match ax_spec {
            AxisSpecManifest::Ref(ref_id) => {
                let &(ref_idx, ref_off) = by_id.get(ref_id.as_str()).ok_or_else(|| {
                    format!(
                        "cal_def '{parent_name}' {axis_label} references unknown cal_def id '{ref_id}'"
                    )
                })?;
                let target = &manifest_defs[ref_idx];
                let count = target.cols;
                if count != expected_count {
                    return Err(format!(
                        "cal_def '{parent_name}' {axis_label} ref '{ref_id}' has {count} elements, expected {expected_count}"
                    ));
                }
                Ok(CalAxisSpec {
                    cal_offset: ref_off,
                    data_type: target.data_type,
                    count,
                    units: target.units.clone(),
                    equation: target.equation.clone(),
                    decimals: target.decimals,
                })
            }
            AxisSpecManifest::Inline {
                symbol,
                address,
                offset,
                data_type,
                count,
                units,
                equation,
                decimals,
            } => {
                let cnt = count.unwrap_or(expected_count);
                if cnt != expected_count {
                    return Err(format!(
                        "cal_def '{parent_name}' {axis_label} count {cnt} != expected {expected_count}"
                    ));
                }
                if let Some(fixed_addr) = address {
                    if *fixed_addr < 0x8000_0000 {
                        return Err(format!(
                            "cal_def '{parent_name}' {axis_label} address 0x{fixed_addr:08X} must be a TC1791 flash address (>= 0x80000000)"
                        ));
                    }
                    // Validate fixed TC1791 flash address (e.g. stock OEM `AXIS_PTS` data).
                    let _ = format::simos18_addr_to_file_offset(*fixed_addr).map_err(|e| {
                        format!(
                            "cal_def '{parent_name}' {axis_label} address 0x{fixed_addr:08X}: {e}"
                        )
                    })?;
                    return Ok(CalAxisSpec {
                        cal_offset: *fixed_addr,
                        data_type: *data_type,
                        count: cnt,
                        units: units.clone(),
                        equation: equation.clone(),
                        decimals: *decimals,
                    });
                }
                let cal_base = cal_base.ok_or_else(|| {
                    format!(
                        "cal_def '{parent_name}' {axis_label} requires a non-empty CAL_CAVE or an explicit OEM 'address'"
                    )
                })?;
                let sym_off = match symbol {
                    Some(sym) => {
                        resolve_cal_symbol_offset(sym, cal_base, cal_len, parsed_elf, symbols)?
                    }
                    None => 0,
                };
                let ax_off = sym_off.checked_add(*offset).ok_or_else(|| {
                    format!("cal_def '{parent_name}' {axis_label} offset overflow")
                })?;
                let ax = CalAxisSpec {
                    cal_offset: ax_off,
                    data_type: *data_type,
                    count: cnt,
                    units: units.clone(),
                    equation: equation.clone(),
                    decimals: *decimals,
                };
                if ax.cal_offset + ax.byte_len() > cal_len {
                    return Err(format!(
                        "cal_def '{parent_name}' {axis_label} (offset 0x{:x}, {}B) exceeds CAL_CAVE size ({cal_len}B)",
                        ax.cal_offset,
                        ax.byte_len()
                    ));
                }
                Ok(ax)
            }
        }
    };

    let mut out = Vec::with_capacity(manifest_defs.len());
    for (d, cal_offset) in manifest_defs.iter().zip(resolved_offsets) {
        let x_axis = d
            .x_axis
            .as_ref()
            .map(|ax| resolve_axis_spec(ax, d.cols, &d.name, "x_axis"))
            .transpose()?;
        let y_axis = d
            .y_axis
            .as_ref()
            .map(|ax| resolve_axis_spec(ax, d.rows, &d.name, "y_axis"))
            .transpose()?;
        out.push(CalDef {
            kind: d.kind,
            name: d.name.clone(),
            description: d.description.clone(),
            category: d.category.clone(),
            cal_offset,
            data_type: d.data_type,
            rows: d.rows,
            cols: d.cols,
            col_major: d.col_major,
            units: d.units.clone(),
            equation: d.equation.clone(),
            decimals: d.decimals,
            min: d.min,
            max: d.max,
            x_axis,
            y_axis,
        });
    }

    Ok(out)
}

fn write_cal_map_json(path: &Path, placements: &[PatchPlacement]) -> Result<(), String> {
    let mut entries = Vec::new();
    for p in placements {
        for sym in &p.symbols {
            if sym.section == SectionId::CalCave {
                entries.push(format!(
                    "    {{\n\
                     \x20     \"patch\": \"{}\",\n\
                     \x20     \"symbol\": \"{}\",\n\
                     \x20     \"tc1791_address\": \"0x{:08X}\",\n\
                     \x20     \"file_offset\": \"0x{:06X}\",\n\
                     \x20     \"size\": {}\n\
                     \x20   }}",
                    sym.patch_name, sym.name, sym.address, sym.file_offset, sym.size
                ));
            }
        }
    }
    let json = if entries.is_empty() {
        "{\n  \"cal_symbols\": []\n}\n".to_string()
    } else {
        format!(
            "{{\n  \"cal_symbols\": [\n{}\n  ]\n}}\n",
            entries.join(",\n")
        )
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, json).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

fn write_merged_sym(path: &Path, placements: &[PatchPlacement]) -> Result<(), String> {
    let mut syms: Vec<&PlacedSymbol> = placements.iter().flat_map(|p| p.symbols.iter()).collect();
    syms.sort_by_key(|s| s.address);
    let mut out = String::new();
    for s in syms {
        let kind_ch = match s.section {
            SectionId::CodeCave => 'T',
            SectionId::CalCave => 'R',
        };
        out.push_str(&format!("{:08x} {} {}\n", s.address, kind_ch, s.name));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(path, out).map_err(|e| format!("failed to write {}: {e}", path.display()))
}

fn resolve_selected_cave(
    alloc: &CaveAllocator,
    kind: CaveKind,
    policy: CavePolicy,
    rel24_pcs: &[u32],
    firmware_len: usize,
) -> Result<(u32, u32, &'static str), String> {
    match policy {
        CavePolicy::Pinned { address, max_size } => {
            let off = simos18_addr_to_file_offset(address)?;
            let max_avail = (firmware_len as u32).saturating_sub(off);
            let size = max_size.unwrap_or(0x4000).min(max_avail);
            if size == 0 {
                return Err(format!(
                    "pinned {} at 0x{address:08x} has 0 usable bytes",
                    kind.label()
                ));
            }
            Ok((address, size, "PINNED"))
        }
        CavePolicy::Auto { min_size, align } => {
            let needed = min_size.unwrap_or(64);
            let cave = alloc
                .best_cave(kind, needed, rel24_pcs)
                .ok_or_else(|| format!("no safe {} found (>= 0x{needed:x} bytes)", kind.label()))?;
            let aligned_addr = cave::align_up(cave.address, align.unwrap_or(4));
            if aligned_addr >= cave.end_address() || cave.end_address() - aligned_addr < needed {
                return Err(format!(
                    "discovered {} at 0x{:08x} too small after alignment",
                    kind.label(),
                    cave.address
                ));
            }
            Ok((
                aligned_addr,
                cave.end_address() - aligned_addr,
                cave.partition,
            ))
        }
    }
}

fn cmd_find_cave(args: &[String]) -> Result<(), String> {
    let mut manifest_path: Option<PathBuf> = None;
    let mut stock_path: Option<PathBuf> = None;
    let mut sw_id_arg: Option<String> = None;
    let mut avoid_paths: Vec<PathBuf> = Vec::new();
    let mut emit_ld: Option<PathBuf> = None;
    let mut include_ld: Option<String> = None;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            "--sw-id" => sw_id_arg = Some(next_arg(args, &mut i, "--sw-id")?),
            "--avoid" => avoid_paths.push(PathBuf::from(next_arg(args, &mut i, "--avoid")?)),
            "--emit-ld" => emit_ld = Some(PathBuf::from(next_arg(args, &mut i, "--emit-ld")?)),
            "--include-ld" => include_ld = Some(next_arg(args, &mut i, "--include-ld")?),
            "--json" => json_out = true,
            arg if !arg.starts_with('-') && manifest_path.is_none() => {
                manifest_path = Some(PathBuf::from(arg));
            }
            other => return Err(format!("unknown argument for find-cave: {other}")),
        }
        i += 1;
    }

    let manifest: Option<PatchManifest> = match &manifest_path {
        Some(p) => Some(load_manifest(p)?),
        None => None,
    };

    let sw_id = sw_id_arg
        .or_else(|| manifest.as_ref().map(|m| m.sw_id.clone()))
        .ok_or("find-cave requires either <patch.json> or --sw-id <id>")?;

    let stock_path = stock_path
        .or_else(|| {
            manifest
                .as_ref()
                .and_then(|m| m.stock.as_deref())
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from(DEFAULT_STOCK));

    let firmware = fs::read(&stock_path)
        .map_err(|e| format!("failed to read stock {}: {e}", stock_path.display()))?;

    let mut alloc = CaveAllocator::from_firmware(&firmware, &sw_id, ScanConfig::default())?;
    for avoid in &avoid_paths {
        let raw = fs::read(avoid)
            .map_err(|e| format!("failed to read --avoid {}: {e}", avoid.display()))?;
        let p = StpPatch::from_bytes(&raw)?;
        alloc.reserve_patch(&p);
    }

    let rel24_pcs: Vec<u32> = manifest
        .as_ref()
        .map(|m| {
            m.hooks
                .iter()
                .filter(|h| h.enabled && matches!(h.kind.as_str(), "call" | "j"))
                .map(|h| h.address)
                .collect()
        })
        .unwrap_or_default();

    let code_policy = manifest.as_ref().map(|m| m.code_cave).unwrap_or_default();
    let cal_policy = manifest.as_ref().map(|m| m.cal_cave).unwrap_or_default();
    let ram_spec = manifest.as_ref().map(|m| m.patch_ram).unwrap_or(RamSpec {
        address: DEFAULT_PATCH_RAM_ORIGIN,
        max_size: DEFAULT_PATCH_RAM_LENGTH,
    });
    cave::validate_patch_ram(ram_spec.address, ram_spec.max_size)?;

    let (code_addr, code_size, code_part) = resolve_selected_cave(
        &alloc,
        CaveKind::Code,
        code_policy,
        &rel24_pcs,
        firmware.len(),
    )?;
    let (cal_addr, cal_size, cal_part) =
        resolve_selected_cave(&alloc, CaveKind::Cal, cal_policy, &[], firmware.len())?;

    if let Some(ld_out) = &emit_ld {
        let mut ld_src = format_memory_ld(
            &sw_id,
            code_addr,
            code_size,
            cal_addr,
            cal_size,
            ram_spec.address,
            ram_spec.max_size,
        );
        if let Some(inc) = &include_ld {
            ld_src.push_str(&format!("\nINCLUDE {inc}\n"));
        }
        if let Some(parent) = ld_out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(ld_out, ld_src)
            .map_err(|e| format!("failed to write {}: {e}", ld_out.display()))?;
    }

    if json_out {
        let caves_json: Vec<String> = alloc
            .caves()
            .iter()
            .map(|c| {
                format!(
                    "    {{\"kind\": \"{}\", \"partition\": \"{}\", \"address\": \"0x{:08X}\", \
                     \"file_offset\": \"0x{:06X}\", \"size\": \"0x{:06X}\", \"fill\": \"0x{:02X}\"}}",
                    c.kind.label(),
                    c.partition,
                    c.address,
                    c.file_offset,
                    c.size,
                    c.fill_byte
                )
            })
            .collect();
        println!(
            "{{\n  \"sw_id\": \"{sw_id}\",\n  \"stock\": \"{}\",\n  \
             \"selected_code_cave\": {{\"partition\": \"{code_part}\", \"address\": \"0x{code_addr:08X}\", \"max_size\": \"0x{code_size:06X}\"}},\n  \
             \"selected_cal_cave\": {{\"partition\": \"{cal_part}\", \"address\": \"0x{cal_addr:08X}\", \"max_size\": \"0x{cal_size:06X}\"}},\n  \
             \"discovered_caves\": [\n{}\n  ]\n}}",
            stock_path.display(),
            caves_json.join(",\n")
        );
    } else {
        println!(
            "Safe caves in {} ({sw_id}, {} discovered):",
            stock_path.display(),
            alloc.caves().len()
        );
        for c in alloc.caves() {
            println!(
                "  {:9} {:5} 0x{:08X}..0x{:08X} (file 0x{:06X}, {:5.1} KiB, fill=0x{:02X}{})",
                c.kind.label(),
                c.partition,
                c.address,
                c.end_address(),
                c.file_offset,
                c.size as f64 / 1024.0,
                c.fill_byte,
                if c.is_trailing { ", trailing" } else { "" }
            );
        }
        println!(
            "Selected: CODE_CAVE = 0x{code_addr:08X} (0x{code_size:X}B, {code_part}), \
             CAL_CAVE = 0x{cal_addr:08X} (0x{cal_size:X}B, {cal_part})"
        );
        if let Some(ld_out) = &emit_ld {
            println!("Emitted linker script -> {}", ld_out.display());
        }
    }

    Ok(())
}

fn validate_and_make_cave_hunk(
    stock: &[u8],
    address: u32,
    max_size: Option<u32>,
    payload: Vec<u8>,
    kind: HunkKind,
    force: bool,
) -> Result<StpHunk, String> {
    if let Some(limit) = max_size
        && payload.len() > limit as usize
    {
        return Err(format!(
            "{} payload ({}B) exceeds manifest max_size (0x{limit:x}B)",
            kind.label(),
            payload.len()
        ));
    }
    let offset = simos18_addr_to_file_offset(address)?;
    let start = offset as usize;
    let end = start + payload.len();
    if end > stock.len() {
        return Err(format!(
            "{} at 0x{address:08x} extends past end of stock binary",
            kind.label()
        ));
    }
    let orig = stock[start..end].to_vec();
    if !force && !orig.iter().all(|&b| b == 0x00 || b == 0xFF) {
        return Err(format!(
            "{} destination 0x{address:08x}..0x{:08x} is not blank in stock (pass --force to override)",
            kind.label(),
            address + payload.len() as u32
        ));
    }
    Ok(StpHunk {
        kind,
        address,
        offset,
        orig_bytes: orig,
        patch_bytes: payload,
    })
}

fn cmd_pack(args: &[String]) -> Result<(), String> {
    let mut manifest_path: Option<PathBuf> = None;
    let mut elf_path: Option<PathBuf> = None;
    let mut code_bin: Option<PathBuf> = None;
    let mut cal_bin: Option<PathBuf> = None;
    let mut sym_path: Option<PathBuf> = None;
    let mut stock_path: Option<PathBuf> = None;
    let mut out_stp: Option<PathBuf> = None;
    let mut out_bin: Option<PathBuf> = None;
    let mut emit_cal_map: Option<PathBuf> = None;
    let mut emit_xdf: Option<PathBuf> = None;
    let mut emit_xml: Option<PathBuf> = None;
    let mut no_xdf = false;
    let mut force_v1 = false;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--elf" => elf_path = Some(PathBuf::from(next_arg(args, &mut i, "--elf")?)),
            "--code-bin" => code_bin = Some(PathBuf::from(next_arg(args, &mut i, "--code-bin")?)),
            "--cal-bin" => cal_bin = Some(PathBuf::from(next_arg(args, &mut i, "--cal-bin")?)),
            "--symbols" => sym_path = Some(PathBuf::from(next_arg(args, &mut i, "--symbols")?)),
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            "-o" | "--out-stp" => {
                out_stp = Some(PathBuf::from(next_arg(args, &mut i, "-o/--out-stp")?))
            }
            "--out-bin" => out_bin = Some(PathBuf::from(next_arg(args, &mut i, "--out-bin")?)),
            "--emit-cal-map" => {
                emit_cal_map = Some(PathBuf::from(next_arg(args, &mut i, "--emit-cal-map")?))
            }
            "--emit-xdf" => emit_xdf = Some(PathBuf::from(next_arg(args, &mut i, "--emit-xdf")?)),
            "--emit-xml" => emit_xml = Some(PathBuf::from(next_arg(args, &mut i, "--emit-xml")?)),
            "--no-xdf" => no_xdf = true,
            "--v1" => force_v1 = true,
            "--force" => force = true,
            arg if !arg.starts_with('-') && manifest_path.is_none() => {
                manifest_path = Some(PathBuf::from(arg));
            }
            other => return Err(format!("unknown argument for pack: {other}")),
        }
        i += 1;
    }

    let manifest_path = manifest_path.ok_or("pack requires <patch.json>")?;
    let out_stp = out_stp.ok_or("pack requires -o <out.stp>")?;
    let manifest = load_manifest(&manifest_path)?;
    let stock_path = stock_path
        .or_else(|| manifest.stock.as_deref().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(DEFAULT_STOCK));
    let stock = fs::read(&stock_path)
        .map_err(|e| format!("failed to read stock {}: {e}", stock_path.display()))?;

    let parsed_elf: Option<ParsedPatchElf> = match &elf_path {
        Some(p) => Some(load_patch_elf(p)?),
        None => None,
    };

    let mut symbols: HashMap<String, u32> = match &sym_path {
        Some(p) if p.is_file() => parse_nm_symbols(p)?,
        _ => HashMap::new(),
    };
    if let Some(elf) = &parsed_elf {
        for (k, v) in &elf.symbols_by_name {
            symbols.entry(k.clone()).or_insert(*v);
        }
    }

    // Resolve code payload + base address
    let (code_payload, code_vma, code_align) = if let Some(elf) = &parsed_elf {
        match &elf.code {
            Some(sec) if !sec.bytes.is_empty() => {
                (Some(sec.bytes.clone()), Some(sec.vma), sec.align)
            }
            _ => (None, None, 4),
        }
    } else if let Some(p) = &code_bin
        && p.is_file()
    {
        let bytes = fs::read(p).map_err(|e| format!("failed to read {}: {e}", p.display()))?;
        if bytes.is_empty() {
            (None, None, 4)
        } else {
            let vma = manifest
                .code_cave
                .pinned_address()
                .or_else(|| symbols.get("__code_cave_start").copied());
            (Some(bytes), vma, manifest.code_cave.align().unwrap_or(4))
        }
    } else {
        (None, None, 4)
    };

    // Resolve cal payload + base address
    let (cal_payload, cal_vma, cal_align) = if let Some(elf) = &parsed_elf {
        match &elf.cal {
            Some(sec) if !sec.bytes.is_empty() => {
                (Some(sec.bytes.clone()), Some(sec.vma), sec.align)
            }
            _ => (None, None, 4),
        }
    } else if let Some(p) = &cal_bin
        && p.is_file()
    {
        let bytes = fs::read(p).map_err(|e| format!("failed to read {}: {e}", p.display()))?;
        if bytes.is_empty() {
            (None, None, 4)
        } else {
            let vma = manifest
                .cal_cave
                .pinned_address()
                .or_else(|| symbols.get("__cal_cave_start").copied());
            (Some(bytes), vma, manifest.cal_cave.align().unwrap_or(4))
        }
    } else {
        (None, None, 4)
    };

    let mut hunks = Vec::new();
    let mut resolved_code_addr: Option<u32> = None;
    let mut resolved_cal_addr: Option<u32> = None;
    let mut resolved_cal_len: u32 = 0;

    if let Some(payload) = code_payload {
        let addr = manifest
            .code_cave
            .pinned_address()
            .or(code_vma)
            .ok_or_else(|| {
                "could not determine CODE_CAVE address (pass --elf, --symbols with __code_cave_start, \
                 or specify code_cave.address in patch.json)"
                    .to_string()
            })?;
        if let Some(elf_addr) = code_vma
            && elf_addr != addr
        {
            return Err(format!(
                "manifest code_cave.address (0x{addr:08x}) does not match linked ELF .text VMA (0x{elf_addr:08x})"
            ));
        }
        hunks.push(validate_and_make_cave_hunk(
            &stock,
            addr,
            manifest.code_cave.max_size(),
            payload,
            HunkKind::CodeCave,
            force,
        )?);
        resolved_code_addr = Some(addr);
    }

    if let Some(payload) = cal_payload {
        let addr = manifest
            .cal_cave
            .pinned_address()
            .or(cal_vma)
            .ok_or_else(|| {
                "could not determine CAL_CAVE address (pass --elf, --symbols with __cal_cave_start, \
                 or specify cal_cave.address in patch.json)"
                    .to_string()
            })?;
        if let Some(elf_addr) = cal_vma
            && elf_addr != addr
        {
            return Err(format!(
                "manifest cal_cave.address (0x{addr:08x}) does not match linked ELF .cal_cave VMA (0x{elf_addr:08x})"
            ));
        }
        let cal_len = payload.len() as u32;
        hunks.push(validate_and_make_cave_hunk(
            &stock,
            addr,
            manifest.cal_cave.max_size(),
            payload,
            HunkKind::CalCave,
            force,
        )?);
        resolved_cal_addr = Some(addr);
        resolved_cal_len = cal_len;
    }

    let mut symbolic_hooks = Vec::new();
    for hook in &manifest.hooks {
        if !hook.enabled {
            continue;
        }
        let target = if let Some(addr) = hook.target_address {
            addr
        } else if let Some(sym) = &hook.target_symbol {
            *symbols
                .get(sym)
                .ok_or_else(|| format!("hook target symbol '{sym}' not found in symbol table"))?
        } else {
            return Err("hook must specify either 'target_symbol' or 'target_address'".into());
        };

        let (kind, encoded) = encode_tricore_hook(&hook.kind, hook.address, target)?;
        let offset = simos18_addr_to_file_offset(hook.address)?;
        let start = offset as usize;
        if start + encoded.len() > stock.len() {
            return Err(format!(
                "hook at 0x{:08x} extends past end of stock binary",
                hook.address
            ));
        }
        let stock_slice = &stock[start..start + encoded.len()];
        let orig = if let Some(expected) = &hook.orig_bytes {
            if expected.len() != encoded.len() {
                return Err(format!(
                    "hook at 0x{:08x} manifest orig_bytes length ({}) != encoded hook length ({})",
                    hook.address,
                    expected.len(),
                    encoded.len()
                ));
            }
            if stock_slice != expected.as_slice() && !force {
                return Err(format!(
                    "hook at 0x{:08x} stock bytes ({}) do not match manifest orig_bytes ({}) (pass --force to override)",
                    hook.address,
                    fmt_hex(stock_slice, stock_slice.len()),
                    fmt_hex(expected, expected.len())
                ));
            }
            expected.clone()
        } else {
            stock_slice.to_vec()
        };
        hunks.push(StpHunk {
            kind,
            address: hook.address,
            offset,
            orig_bytes: orig,
            patch_bytes: encoded.to_vec(),
        });

        // Record symbolic hook domain for .stp v2 relocation
        if let Some(elf) = &parsed_elf {
            let (domain, target_off) = if let Some(sym_name) = &hook.target_symbol
                && let Some(exp) = elf.exported_symbols.iter().find(|s| &s.name == sym_name)
            {
                let d = match exp.section {
                    SectionId::CodeCave => RelocDomain::CodeCave,
                    SectionId::CalCave => RelocDomain::CalCave,
                };
                (d, exp.offset as i32)
            } else if let Some(c) = &elf.code
                && target >= c.vma
                && target < c.vma + c.bytes.len() as u32
            {
                (RelocDomain::CodeCave, (target - c.vma) as i32)
            } else if let Some(c) = &elf.cal
                && target >= c.vma
                && target < c.vma + c.bytes.len() as u32
            {
                (RelocDomain::CalCave, (target - c.vma) as i32)
            } else {
                (RelocDomain::ExternalFixed, target as i32)
            };
            symbolic_hooks.push(StpSymbolicHook {
                kind,
                domain,
                hook_address: hook.address,
                target_offset_or_addr: target_off,
            });
        }
    }

    if hunks.is_empty() {
        return Err(
            "no hunks generated (provide --elf, --code-bin, --cal-bin, or enabled hooks)".into(),
        );
    }

    let reloc_meta = if !force_v1 && let Some(elf) = &parsed_elf {
        // Only keep symbols belonging to non-empty caves
        let exported: Vec<ExportedSymbol> = elf
            .exported_symbols
            .iter()
            .filter(|s| match s.section {
                SectionId::CodeCave => resolved_code_addr.is_some(),
                SectionId::CalCave => resolved_cal_addr.is_some(),
            })
            .cloned()
            .collect();

        Some(StpRelocMeta {
            code_cave: StpCaveMeta {
                present: resolved_code_addr.is_some(),
                pinned: manifest.code_cave.is_pinned(),
                align: manifest.code_cave.align().unwrap_or(code_align).max(4),
                default_address: resolved_code_addr.unwrap_or(0),
            },
            cal_cave: StpCaveMeta {
                present: resolved_cal_addr.is_some(),
                pinned: manifest.cal_cave.is_pinned(),
                align: manifest.cal_cave.align().unwrap_or(cal_align).max(4),
                default_address: resolved_cal_addr.unwrap_or(0),
            },
            relocs: elf.relocs.clone(),
            symbols: exported,
            hooks: symbolic_hooks,
        })
    } else {
        None
    };

    let cal_defs = resolve_manifest_cal_defs(
        &manifest.cal_defs,
        resolved_cal_addr,
        resolved_cal_len,
        parsed_elf.as_ref(),
        &symbols,
    )?;

    let version = if reloc_meta.is_some() || !cal_defs.is_empty() {
        STP_VERSION_V2
    } else {
        STP_VERSION_V1
    };

    let patch = StpPatch {
        version,
        flags: 0,
        target_size: stock.len() as u32,
        sw_id: manifest.sw_id,
        name: manifest.name,
        payload_crc32: 0,
        hunks,
        reloc_meta,
        cal_defs,
    };

    let raw = patch.to_bytes()?;
    let parsed = StpPatch::from_bytes(&raw)?;
    if let Some(parent) = out_stp.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out_stp, &raw).map_err(|e| format!("failed to write {}: {e}", out_stp.display()))?;

    let total_bytes: usize = parsed.hunks.iter().map(|h| h.patch_bytes.len()).sum();
    let mode_tag = if parsed.is_relocatable() {
        "v2 relocatable"
    } else {
        "v1 fixed"
    };
    println!(
        "Packed '{}' ({mode_tag}, {} hunk(s), {} bytes, crc32=0x{:08x}) -> {}",
        parsed.name,
        parsed.hunks.len(),
        total_bytes,
        parsed.payload_crc32,
        out_stp.display()
    );

    if let Some(meta) = &parsed.reloc_meta
        && let Some(cal_base) = resolved_cal_addr
    {
        for sym in meta
            .symbols
            .iter()
            .filter(|s| s.section == SectionId::CalCave)
        {
            let addr = cal_base + sym.offset;
            if let Ok(off) = simos18_addr_to_file_offset(addr) {
                println!(
                    "  CAL symbol {:24} @ 0x{addr:08X} (file 0x{off:06X}, {}B)",
                    sym.name, sym.size
                );
            }
        }
    }

    let mut placements_for_map: Option<Vec<PatchPlacement>> = None;
    let target_size = stock.len() as u32;
    let mut auto_xdf_path: Option<PathBuf> = None;
    if let Some(bin_out) = out_bin {
        let mut firmware = stock.clone();
        let placements =
            inject_patches_into_buffer(&mut firmware, std::slice::from_ref(&parsed), false, force)?;
        if let Some(parent) = bin_out.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&bin_out, &firmware)
            .map_err(|e| format!("failed to write {}: {e}", bin_out.display()))?;
        println!("Injected patched firmware -> {}", bin_out.display());
        if emit_xdf.is_none()
            && !no_xdf
            && placements
                .iter()
                .any(|p| p.to_export().has_calibration_data())
        {
            auto_xdf_path = Some(default_xdf_path_for_bin(&bin_out));
        }
        placements_for_map = Some(placements);
    }

    let xdf_target = emit_xdf.or(auto_xdf_path);
    if emit_cal_map.is_some() || xdf_target.is_some() || emit_xml.is_some() {
        let placements = match placements_for_map {
            Some(p) => p,
            None => {
                let mut scratch = stock;
                inject_patches_into_buffer(&mut scratch, &[parsed], true, force)?
            }
        };
        if let Some(cal_map_out) = emit_cal_map {
            write_cal_map_json(&cal_map_out, &placements)?;
            println!(
                "Emitted calibration offset map -> {}",
                cal_map_out.display()
            );
        }
        if let Some(xdf_out) = xdf_target {
            write_xdf_file(&xdf_out, &placements, target_size)?;
            println!("Emitted TunerPro XDF -> {}", xdf_out.display());
        }
        if let Some(xml_out) = emit_xml {
            write_xml_file(&xml_out, &placements, target_size)?;
            println!("Emitted patch XML map -> {}", xml_out.display());
        }
    }

    Ok(())
}

/// Resolve, dynamically relocate (for `.stp` v2 unless `no_reloc`), check overlaps, and inject
/// one or more `.stp` patches into `firmware`.
fn inject_patches_into_buffer(
    firmware: &mut [u8],
    patches: &[StpPatch],
    no_reloc: bool,
    force: bool,
) -> Result<Vec<PatchPlacement>, String> {
    for patch in patches {
        if firmware.len() != patch.target_size as usize {
            return Err(format!(
                "stock size 0x{:x} != patch '{}' target size 0x{:x}",
                firmware.len(),
                patch.name,
                patch.target_size
            ));
        }
    }

    let needs_allocator = !no_reloc
        && patches.iter().any(|p| {
            p.reloc_meta.as_ref().is_some_and(|m| {
                (m.code_cave.present && !m.code_cave.pinned)
                    || (m.cal_cave.present && !m.cal_cave.pinned)
            })
        });

    let mut allocators: HashMap<String, CaveAllocator> = HashMap::new();
    if needs_allocator {
        for p in patches {
            if p.reloc_meta.is_some() && !allocators.contains_key(&p.sw_id) {
                let alloc =
                    CaveAllocator::from_firmware(firmware, &p.sw_id, ScanConfig::default())?;
                allocators.insert(p.sw_id.clone(), alloc);
            }
        }
        // Pass 1: Reserve all fixed v1 patches, raw/hook hunks, and pinned v2 caves up front
        for p in patches {
            for h in &p.hunks {
                let is_fixed = match (&p.reloc_meta, h.kind) {
                    (Some(m), HunkKind::CodeCave) => m.code_cave.pinned,
                    (Some(m), HunkKind::CalCave) => m.cal_cave.pinned,
                    _ => true,
                };
                if is_fixed {
                    for alloc in allocators.values_mut() {
                        alloc.reserve_range(h.address, h.patch_bytes.len() as u32);
                    }
                }
            }
        }
    }

    // Pass 2: Materialize final hunks for every patch (allocating & relocating v2 caves)
    let mut resolved_per_patch: Vec<(String, Vec<StpHunk>)> = Vec::with_capacity(patches.len());
    let mut placements: Vec<PatchPlacement> = Vec::with_capacity(patches.len());

    for patch in patches {
        if no_reloc || patch.reloc_meta.is_none() {
            let mismatches = patch.verify_stock(firmware)?;
            if !mismatches.is_empty() && !force {
                return Err(format!(
                    "patch '{}' stock mismatch on hunk(s) {:?} (use --force to override)",
                    patch.name, mismatches
                ));
            }
            let code_info = patch
                .hunks
                .iter()
                .find(|h| h.kind == HunkKind::CodeCave)
                .map(|h| (h.address, h.patch_bytes.len() as u32, false));
            let cal_info = patch
                .hunks
                .iter()
                .find(|h| h.kind == HunkKind::CalCave)
                .map(|h| (h.address, h.patch_bytes.len() as u32, false));
            let mut syms = Vec::new();
            if let Some(meta) = &patch.reloc_meta {
                for s in &meta.symbols {
                    let base = match s.section {
                        SectionId::CodeCave => code_info.map(|c| c.0),
                        SectionId::CalCave => cal_info.map(|c| c.0),
                    };
                    if let Some(b) = base
                        && let Ok(off) = simos18_addr_to_file_offset(b + s.offset)
                    {
                        syms.push(PlacedSymbol {
                            patch_name: patch.name.clone(),
                            name: s.name.clone(),
                            section: s.section,
                            address: b + s.offset,
                            file_offset: off,
                            size: s.size,
                        });
                    }
                }
            }
            placements.push(PatchPlacement {
                patch_name: patch.name.clone(),
                sw_id: patch.sw_id.clone(),
                code_cave: code_info,
                cal_cave: cal_info,
                symbols: syms,
                cal_defs: patch.cal_defs.clone(),
            });
            resolved_per_patch.push((patch.name.clone(), patch.hunks.clone()));
            continue;
        }

        let meta = patch.reloc_meta.as_ref().unwrap();

        // Verify stock bytes for all fixed hunks (hooks, raw hunks, and any pinned caves)
        let mut fixed_mismatches = Vec::new();
        for (idx, h) in patch.hunks.iter().enumerate() {
            let check = match h.kind {
                HunkKind::CodeCave => meta.code_cave.pinned,
                HunkKind::CalCave => meta.cal_cave.pinned,
                _ => true,
            };
            if check {
                let start = h.offset as usize;
                let end = start + h.orig_bytes.len();
                if end > firmware.len() || firmware[start..end] != h.orig_bytes[..] {
                    fixed_mismatches.push(idx);
                }
            }
        }
        if !fixed_mismatches.is_empty() && !force {
            return Err(format!(
                "patch '{}' stock mismatch on hunk(s) {:?} (use --force to override)",
                patch.name, fixed_mismatches
            ));
        }

        let rel24_pcs: Vec<u32> = meta
            .hooks
            .iter()
            .filter(|hk| matches!(hk.kind, HunkKind::HookCall | HunkKind::HookJump))
            .map(|hk| hk.hook_address)
            .collect();

        let orig_code_hunk = patch.hunks.iter().find(|h| h.kind == HunkKind::CodeCave);
        let orig_cal_hunk = patch.hunks.iter().find(|h| h.kind == HunkKind::CalCave);

        let code_base = if let Some(ch) = orig_code_hunk {
            if meta.code_cave.pinned {
                Some(ch.address)
            } else {
                let alloc = allocators
                    .get_mut(&patch.sw_id)
                    .ok_or_else(|| format!("missing cave allocator for sw_id '{}'", patch.sw_id))?;
                let (addr, _) = alloc.allocate(
                    CaveKind::Code,
                    ch.patch_bytes.len() as u32,
                    meta.code_cave.align,
                    &rel24_pcs,
                )?;
                // Reserve across any other sw_id allocators sharing this firmware image
                for (k, other_alloc) in &mut allocators {
                    if k != &patch.sw_id {
                        other_alloc
                            .reserve_range(addr, cave::align_up(ch.patch_bytes.len() as u32, 16));
                    }
                }
                Some(addr)
            }
        } else {
            None
        };

        let cal_base = if let Some(ch) = orig_cal_hunk {
            if meta.cal_cave.pinned {
                Some(ch.address)
            } else {
                let alloc = allocators
                    .get_mut(&patch.sw_id)
                    .ok_or_else(|| format!("missing cave allocator for sw_id '{}'", patch.sw_id))?;
                let (addr, _) = alloc.allocate(
                    CaveKind::Cal,
                    ch.patch_bytes.len() as u32,
                    meta.cal_cave.align,
                    &[],
                )?;
                for (k, other_alloc) in &mut allocators {
                    if k != &patch.sw_id {
                        other_alloc
                            .reserve_range(addr, cave::align_up(ch.patch_bytes.len() as u32, 16));
                    }
                }
                Some(addr)
            }
        } else {
            None
        };

        let mut code_bytes = orig_code_hunk.map(|h| h.patch_bytes.clone());
        let mut cal_bytes = orig_cal_hunk.map(|h| h.patch_bytes.clone());

        if let Some(c_buf) = code_bytes.as_deref_mut() {
            relocate_sections(
                c_buf,
                code_base.unwrap(),
                cal_bytes.as_deref_mut(),
                cal_base,
                &meta.relocs,
            )?;
        } else if let Some(cal_buf) = cal_bytes.as_deref_mut() {
            let mut empty_code = [];
            relocate_sections(&mut empty_code, 0, Some(cal_buf), cal_base, &meta.relocs)?;
        }

        // Re-encode symbolic hooks for the newly assigned cave bases
        let mut hook_map: HashMap<u32, [u8; 4]> = HashMap::new();
        for hk in &meta.hooks {
            let target = hk.resolve_target(code_base, cal_base)?;
            let kind_str = hk
                .kind
                .hook_kind_str()
                .ok_or_else(|| format!("invalid symbolic hook kind {:?}", hk.kind))?;
            let (_, encoded) = encode_tricore_hook(kind_str, hk.hook_address, target)?;
            hook_map.insert(hk.hook_address, encoded);
        }

        let mut new_hunks = Vec::with_capacity(patch.hunks.len());
        for h in &patch.hunks {
            match h.kind {
                HunkKind::CodeCave => {
                    let addr = code_base.unwrap();
                    let payload = code_bytes.take().unwrap();
                    new_hunks.push(validate_and_make_cave_hunk(
                        firmware,
                        addr,
                        None,
                        payload,
                        HunkKind::CodeCave,
                        force,
                    )?);
                }
                HunkKind::CalCave => {
                    let addr = cal_base.unwrap();
                    let payload = cal_bytes.take().unwrap();
                    new_hunks.push(validate_and_make_cave_hunk(
                        firmware,
                        addr,
                        None,
                        payload,
                        HunkKind::CalCave,
                        force,
                    )?);
                }
                HunkKind::HookCall | HunkKind::HookJump | HunkKind::HookPtr32 => {
                    let mut updated = h.clone();
                    if let Some(enc) = hook_map.get(&h.address) {
                        updated.patch_bytes = enc.to_vec();
                    }
                    new_hunks.push(updated);
                }
                HunkKind::Raw => new_hunks.push(h.clone()),
            }
        }

        let mut placed_syms = Vec::new();
        for s in &meta.symbols {
            let base = match s.section {
                SectionId::CodeCave => code_base,
                SectionId::CalCave => cal_base,
            };
            if let Some(b) = base {
                let addr = b + s.offset;
                let file_offset = simos18_addr_to_file_offset(addr)?;
                placed_syms.push(PlacedSymbol {
                    patch_name: patch.name.clone(),
                    name: s.name.clone(),
                    section: s.section,
                    address: addr,
                    file_offset,
                    size: s.size,
                });
            }
        }

        placements.push(PatchPlacement {
            patch_name: patch.name.clone(),
            sw_id: patch.sw_id.clone(),
            code_cave: orig_code_hunk.map(|h| {
                let addr = code_base.unwrap();
                (addr, h.patch_bytes.len() as u32, addr != h.address)
            }),
            cal_cave: orig_cal_hunk.map(|h| {
                let addr = cal_base.unwrap();
                (addr, h.patch_bytes.len() as u32, addr != h.address)
            }),
            symbols: placed_syms,
            cal_defs: patch.cal_defs.clone(),
        });
        resolved_per_patch.push((patch.name.clone(), new_hunks));
    }

    // Pass 3: Verify zero cross-patch hunk collisions and apply bytes
    let mut claimed: Vec<(u32, u32, String)> = Vec::new();
    for (owner_name, hunks) in &resolved_per_patch {
        for h in hunks {
            let start = h.offset;
            let end = h.offset + h.patch_bytes.len() as u32;
            for (c_start, c_end, prev_owner) in &claimed {
                if start < *c_end && *c_start < end {
                    return Err(format!(
                        "hunk collision at 0x{start:06x}..0x{end:06x} between '{prev_owner}' and '{owner_name}'"
                    ));
                }
            }
            claimed.push((start, end, owner_name.clone()));
        }
    }

    for (_, hunks) in &resolved_per_patch {
        for h in hunks {
            let start = h.offset as usize;
            let end = start + h.patch_bytes.len();
            firmware[start..end].copy_from_slice(&h.patch_bytes);
        }
    }

    Ok(placements)
}

fn cmd_inject(args: &[String]) -> Result<(), String> {
    let mut patch_paths: Vec<PathBuf> = Vec::new();
    let mut stock_path: Option<PathBuf> = None;
    let mut out_bin: Option<PathBuf> = None;
    let mut emit_cal_map: Option<PathBuf> = None;
    let mut emit_xdf: Option<PathBuf> = None;
    let mut emit_xml: Option<PathBuf> = None;
    let mut emit_sym: Option<PathBuf> = None;
    let mut no_xdf = false;
    let mut no_reloc = false;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            "-o" | "--out" => out_bin = Some(PathBuf::from(next_arg(args, &mut i, "-o/--out")?)),
            "--emit-cal-map" => {
                emit_cal_map = Some(PathBuf::from(next_arg(args, &mut i, "--emit-cal-map")?))
            }
            "--emit-xdf" => emit_xdf = Some(PathBuf::from(next_arg(args, &mut i, "--emit-xdf")?)),
            "--emit-xml" => emit_xml = Some(PathBuf::from(next_arg(args, &mut i, "--emit-xml")?)),
            "--emit-sym" => emit_sym = Some(PathBuf::from(next_arg(args, &mut i, "--emit-sym")?)),
            "--no-xdf" => no_xdf = true,
            "--no-reloc" => no_reloc = true,
            "--force" => force = true,
            arg if !arg.starts_with('-') => patch_paths.push(PathBuf::from(arg)),
            other => return Err(format!("unknown argument for inject: {other}")),
        }
        i += 1;
    }

    if patch_paths.is_empty() {
        return Err("inject requires at least one <patch.stp>".into());
    }
    let out_bin = out_bin.ok_or("inject requires -o <out.bin>")?;
    let stock_path = stock_path.unwrap_or_else(|| PathBuf::from(DEFAULT_STOCK));

    let mut firmware = fs::read(&stock_path)
        .map_err(|e| format!("failed to read stock {}: {e}", stock_path.display()))?;

    let mut patches = Vec::with_capacity(patch_paths.len());
    for p in &patch_paths {
        let raw = fs::read(p).map_err(|e| format!("failed to read {}: {e}", p.display()))?;
        patches.push(StpPatch::from_bytes(&raw)?);
    }

    let placements = inject_patches_into_buffer(&mut firmware, &patches, no_reloc, force)?;

    if let Some(parent) = out_bin.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out_bin, &firmware)
        .map_err(|e| format!("failed to write {}: {e}", out_bin.display()))?;

    let total_hunks: usize = patches.iter().map(|p| p.hunks.len()).sum();
    let total_bytes: usize = patches
        .iter()
        .flat_map(|p| p.hunks.iter())
        .map(|h| h.patch_bytes.len())
        .sum();
    println!(
        "Injected {} patch(es) ({} hunk(s), {} bytes) into {} -> {}",
        patches.len(),
        total_hunks,
        total_bytes,
        stock_path.display(),
        out_bin.display()
    );

    for p in &placements {
        if let Some((addr, len, moved)) = p.code_cave {
            println!(
                "  [{}] CODE_CAVE @ 0x{addr:08X}..0x{:08X} ({}B{})",
                p.patch_name,
                addr + len,
                len,
                if moved { ", relocated" } else { "" }
            );
        }
        if let Some((addr, len, moved)) = p.cal_cave {
            println!(
                "  [{}] CAL_CAVE  @ 0x{addr:08X}..0x{:08X} ({}B{})",
                p.patch_name,
                addr + len,
                len,
                if moved { ", relocated" } else { "" }
            );
        }
        for sym in p.symbols.iter().filter(|s| s.section == SectionId::CalCave) {
            println!(
                "    CAL {:24} -> 0x{:08X} (file 0x{:06X}, {}B)",
                sym.name, sym.address, sym.file_offset, sym.size
            );
        }
    }

    if let Some(cal_map_out) = emit_cal_map {
        write_cal_map_json(&cal_map_out, &placements)?;
        println!(
            "Emitted calibration offset map -> {}",
            cal_map_out.display()
        );
    }

    let xdf_out = emit_xdf.or_else(|| {
        if !no_xdf
            && placements
                .iter()
                .any(|p| p.to_export().has_calibration_data())
        {
            Some(default_xdf_path_for_bin(&out_bin))
        } else {
            None
        }
    });
    if let Some(xdf_path) = xdf_out {
        write_xdf_file(&xdf_path, &placements, firmware.len() as u32)?;
        println!("Emitted TunerPro XDF -> {}", xdf_path.display());
    }
    if let Some(xml_path) = emit_xml {
        write_xml_file(&xml_path, &placements, firmware.len() as u32)?;
        println!("Emitted patch XML map -> {}", xml_path.display());
    }
    if let Some(sym_out) = emit_sym {
        write_merged_sym(&sym_out, &placements)?;
        println!("Emitted merged symbol table -> {}", sym_out.display());
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PatchStatus {
    Installed,
    InstalledCalModified,
    NotInstalled,
    Conflict,
}

impl PatchStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Installed => "INSTALLED",
            Self::InstalledCalModified => "INSTALLED (cal modified/tuned)",
            Self::NotInstalled => "NOT INSTALLED",
            Self::Conflict => "CONFLICT / PARTIAL",
        }
    }

    fn is_installed(self) -> bool {
        matches!(self, Self::Installed | Self::InstalledCalModified)
    }
}

#[derive(Debug, Clone)]
struct PatchCheckReport {
    patch_name: String,
    status: PatchStatus,
    code_cave: Option<(u32, u32, bool)>,
    cal_cave: Option<(u32, u32, bool)>,
    detail: String,
}

fn slice_matches(firmware: &[u8], offset: u32, expected: &[u8]) -> bool {
    let start = offset as usize;
    let Some(end) = start.checked_add(expected.len()) else {
        return false;
    };
    firmware.get(start..end).is_some_and(|s| s == expected)
}

/// Detect whether `patch` is installed in `firmware`, including locating dynamically relocated
/// `.stp` v2 `CODE_CAVE` and `CAL_CAVE` blocks by decoding live TriCore hooks and relocations.
fn check_patch_in_firmware(firmware: &[u8], patch: &StpPatch) -> Result<PatchCheckReport, String> {
    if firmware.len() != patch.target_size as usize {
        return Err(format!(
            "binary size 0x{:x} != patch '{}' target size 0x{:x}",
            firmware.len(),
            patch.name,
            patch.target_size
        ));
    }

    let orig_code_hunk = patch.hunks.iter().find(|h| h.kind == HunkKind::CodeCave);
    let orig_cal_hunk = patch.hunks.iter().find(|h| h.kind == HunkKind::CalCave);

    // Fixed `.stp` v1 path
    let Some(meta) = &patch.reloc_meta else {
        let all_orig = patch
            .hunks
            .iter()
            .all(|h| slice_matches(firmware, h.offset, &h.orig_bytes));
        if all_orig {
            return Ok(PatchCheckReport {
                patch_name: patch.name.clone(),
                status: PatchStatus::NotInstalled,
                code_cave: None,
                cal_cave: None,
                detail: "all hunks match stock bytes".into(),
            });
        }

        let all_patched = patch
            .hunks
            .iter()
            .all(|h| slice_matches(firmware, h.offset, &h.patch_bytes));
        let non_cal_patched = patch
            .hunks
            .iter()
            .filter(|h| h.kind != HunkKind::CalCave)
            .all(|h| slice_matches(firmware, h.offset, &h.patch_bytes));

        let code_cave = orig_code_hunk.map(|h| (h.address, h.patch_bytes.len() as u32, false));
        let cal_cave = orig_cal_hunk.map(|h| (h.address, h.patch_bytes.len() as u32, false));

        if all_patched {
            return Ok(PatchCheckReport {
                patch_name: patch.name.clone(),
                status: PatchStatus::Installed,
                code_cave,
                cal_cave,
                detail: "all hunks match patch bytes".into(),
            });
        }
        if non_cal_patched && orig_cal_hunk.is_some() {
            return Ok(PatchCheckReport {
                patch_name: patch.name.clone(),
                status: PatchStatus::InstalledCalModified,
                code_cave,
                cal_cave,
                detail: "code & hooks match; CAL_CAVE bytes differ (likely tuned)".into(),
            });
        }
        return Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::Conflict,
            code_cave,
            cal_cave,
            detail: "some hunks match neither stock nor this patch".into(),
        });
    };

    // Relocatable `.stp` v2 path
    let fixed_hunks: Vec<&StpHunk> = patch
        .hunks
        .iter()
        .filter(|h| !matches!(h.kind, HunkKind::CodeCave | HunkKind::CalCave))
        .collect();

    if !fixed_hunks.is_empty()
        && fixed_hunks
            .iter()
            .all(|h| slice_matches(firmware, h.offset, &h.orig_bytes))
    {
        return Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::NotInstalled,
            code_cave: None,
            cal_cave: None,
            detail: "all hook/fixed hunks match stock bytes".into(),
        });
    }

    // Infer live CODE_CAVE base address from hooks (or pinned/default address)
    let live_code_base: Option<u32> = if let Some(ch) = orig_code_hunk {
        if meta.code_cave.pinned {
            Some(ch.address)
        } else {
            let mut inferred = None;
            for hk in &meta.hooks {
                if hk.domain != RelocDomain::CodeCave {
                    continue;
                }
                if let Ok(hk_off) = simos18_addr_to_file_offset(hk.hook_address)
                    && let Some(raw4) = firmware.get(hk_off as usize..hk_off as usize + 4)
                    && let Some(target) = decode_tricore_hook(
                        hk.kind,
                        hk.hook_address,
                        [raw4[0], raw4[1], raw4[2], raw4[3]],
                    )
                {
                    let candidate = (target as i64 - hk.target_offset_or_addr as i64) as u32;
                    if simos18_addr_to_file_offset(candidate).is_ok() {
                        inferred = Some(candidate);
                        break;
                    }
                }
            }
            inferred.or(Some(ch.address))
        }
    } else {
        None
    };

    // Infer live CAL_CAVE base address from hooks or CodeCave -> CalCave relocations
    let live_cal_base: Option<u32> = if let Some(ch) = orig_cal_hunk {
        if meta.cal_cave.pinned {
            Some(ch.address)
        } else {
            let mut inferred = None;
            for hk in &meta.hooks {
                if hk.domain != RelocDomain::CalCave {
                    continue;
                }
                if let Ok(hk_off) = simos18_addr_to_file_offset(hk.hook_address)
                    && let Some(raw4) = firmware.get(hk_off as usize..hk_off as usize + 4)
                    && let Some(target) = decode_tricore_hook(
                        hk.kind,
                        hk.hook_address,
                        [raw4[0], raw4[1], raw4[2], raw4[3]],
                    )
                {
                    let candidate = (target as i64 - hk.target_offset_or_addr as i64) as u32;
                    if simos18_addr_to_file_offset(candidate).is_ok() {
                        inferred = Some(candidate);
                        break;
                    }
                }
            }
            if inferred.is_none()
                && let (Some(c_base), Some(c_hunk)) = (live_code_base, orig_code_hunk)
                && let Ok(c_off) = simos18_addr_to_file_offset(c_base)
                && let Some(live_code_slice) =
                    firmware.get(c_off as usize..c_off as usize + c_hunk.patch_bytes.len())
            {
                inferred = infer_cal_base_from_code(live_code_slice, &meta.relocs)
                    .filter(|&addr| simos18_addr_to_file_offset(addr).is_ok());
            }
            inferred.or(Some(ch.address))
        }
    } else {
        None
    };

    // If a hook-less v2 patch has all default caves matching stock, treat as NotInstalled
    if fixed_hunks.is_empty()
        && patch
            .hunks
            .iter()
            .all(|h| slice_matches(firmware, h.offset, &h.orig_bytes))
    {
        return Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::NotInstalled,
            code_cave: None,
            cal_cave: None,
            detail: "all hunks match stock bytes".into(),
        });
    }

    // Re-materialize expected relocated code/cal bytes and hooks for (live_code_base, live_cal_base)
    let mut expected_code = orig_code_hunk.map(|h| h.patch_bytes.clone());
    let mut expected_cal = orig_cal_hunk.map(|h| h.patch_bytes.clone());
    let reloc_ok = if let Some(c_buf) = expected_code.as_deref_mut() {
        relocate_sections(
            c_buf,
            live_code_base.unwrap(),
            expected_cal.as_deref_mut(),
            live_cal_base,
            &meta.relocs,
        )
        .is_ok()
    } else if let Some(cal_buf) = expected_cal.as_deref_mut() {
        let mut empty = [];
        relocate_sections(&mut empty, 0, Some(cal_buf), live_cal_base, &meta.relocs).is_ok()
    } else {
        true
    };

    if !reloc_ok {
        return Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::Conflict,
            code_cave: None,
            cal_cave: None,
            detail: "hook targets point to invalid/unrelocatable address".into(),
        });
    }

    let mut expected_hooks: HashMap<u32, [u8; 4]> = HashMap::new();
    for hk in &meta.hooks {
        let Ok(target) = hk.resolve_target(live_code_base, live_cal_base) else {
            return Ok(PatchCheckReport {
                patch_name: patch.name.clone(),
                status: PatchStatus::Conflict,
                code_cave: None,
                cal_cave: None,
                detail: "could not resolve symbolic hook target".into(),
            });
        };
        let Some(kind_str) = hk.kind.hook_kind_str() else {
            return Err(format!("invalid symbolic hook kind {:?}", hk.kind));
        };
        let Ok((_, encoded)) = encode_tricore_hook(kind_str, hk.hook_address, target) else {
            return Ok(PatchCheckReport {
                patch_name: patch.name.clone(),
                status: PatchStatus::Conflict,
                code_cave: None,
                cal_cave: None,
                detail: "hook target out of TriCore branch range".into(),
            });
        };
        expected_hooks.insert(hk.hook_address, encoded);
    }

    let hooks_match = fixed_hunks.iter().all(|h| {
        if let Some(exp) = expected_hooks.get(&h.address) {
            slice_matches(firmware, h.offset, exp)
        } else {
            slice_matches(firmware, h.offset, &h.patch_bytes)
        }
    });

    let code_match = match (live_code_base, &expected_code) {
        (Some(base), Some(exp)) => {
            simos18_addr_to_file_offset(base).is_ok_and(|off| slice_matches(firmware, off, exp))
        }
        _ => true,
    };

    let cal_match = match (live_cal_base, &expected_cal) {
        (Some(base), Some(exp)) => {
            simos18_addr_to_file_offset(base).is_ok_and(|off| slice_matches(firmware, off, exp))
        }
        _ => true,
    };

    let code_info = orig_code_hunk.and_then(|h| {
        live_code_base.map(|base| (base, h.patch_bytes.len() as u32, base != h.address))
    });
    let cal_info = orig_cal_hunk.and_then(|h| {
        live_cal_base.map(|base| (base, h.patch_bytes.len() as u32, base != h.address))
    });

    if hooks_match && code_match && cal_match {
        Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::Installed,
            code_cave: code_info,
            cal_cave: cal_info,
            detail: "all hooks, code, and cal bytes match".into(),
        })
    } else if hooks_match && code_match && !cal_match && orig_cal_hunk.is_some() {
        Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::InstalledCalModified,
            code_cave: code_info,
            cal_cave: cal_info,
            detail: "hooks & code match; CAL_CAVE bytes differ (likely tuned)".into(),
        })
    } else {
        Ok(PatchCheckReport {
            patch_name: patch.name.clone(),
            status: PatchStatus::Conflict,
            code_cave: code_info,
            cal_cave: cal_info,
            detail: format!(
                "mismatch (hooks_match={hooks_match}, code_match={code_match}, cal_match={cal_match})"
            ),
        })
    }
}

/// Remove one or more patches from `firmware` atomically, restoring hook/raw stock bytes and
/// clearing their live (possibly relocated) `CODE_CAVE` and `CAL_CAVE` regions.
fn remove_patches_from_buffer(
    firmware: &mut [u8],
    patches: &[StpPatch],
    force: bool,
) -> Result<Vec<PatchCheckReport>, String> {
    let mut reports = Vec::with_capacity(patches.len());
    for patch in patches {
        let rep = check_patch_in_firmware(firmware, patch)?;
        match rep.status {
            PatchStatus::Installed | PatchStatus::InstalledCalModified => {}
            PatchStatus::NotInstalled => {
                return Err(format!(
                    "patch '{}' is not installed in target binary",
                    patch.name
                ));
            }
            PatchStatus::Conflict if !force => {
                return Err(format!(
                    "patch '{}' cannot be safely removed ({}; pass --force to override)",
                    patch.name, rep.detail
                ));
            }
            PatchStatus::Conflict => {}
        }
        reports.push(rep);
    }

    for (patch, rep) in patches.iter().zip(reports.iter()) {
        for h in &patch.hunks {
            match h.kind {
                HunkKind::CodeCave => {
                    let addr = rep.code_cave.map(|c| c.0).unwrap_or(h.address);
                    let off = simos18_addr_to_file_offset(addr)? as usize;
                    let end = off + h.orig_bytes.len();
                    if end > firmware.len() {
                        return Err(format!(
                            "CODE_CAVE at 0x{addr:08x} extends past end of binary"
                        ));
                    }
                    firmware[off..end].copy_from_slice(&h.orig_bytes);
                }
                HunkKind::CalCave => {
                    let addr = rep.cal_cave.map(|c| c.0).unwrap_or(h.address);
                    let off = simos18_addr_to_file_offset(addr)? as usize;
                    let end = off + h.orig_bytes.len();
                    if end > firmware.len() {
                        return Err(format!(
                            "CAL_CAVE at 0x{addr:08x} extends past end of binary"
                        ));
                    }
                    firmware[off..end].copy_from_slice(&h.orig_bytes);
                }
                _ => {
                    let off = h.offset as usize;
                    let end = off + h.orig_bytes.len();
                    firmware[off..end].copy_from_slice(&h.orig_bytes);
                }
            }
        }
    }

    Ok(reports)
}

fn print_check_report(rep: &PatchCheckReport) {
    println!(
        "  [{:16}] {} — {}",
        rep.patch_name,
        rep.status.label(),
        rep.detail
    );
    if let Some((addr, len, moved)) = rep.code_cave {
        println!(
            "    CODE_CAVE @ 0x{addr:08X}..0x{:08X} ({len}B{})",
            addr + len,
            if moved { ", relocated" } else { "" }
        );
    }
    if let Some((addr, len, moved)) = rep.cal_cave {
        println!(
            "    CAL_CAVE  @ 0x{addr:08X}..0x{:08X} ({len}B{})",
            addr + len,
            if moved { ", relocated" } else { "" }
        );
    }
}

fn cmd_check(args: &[String]) -> Result<(), String> {
    let mut patch_paths: Vec<PathBuf> = Vec::new();
    let mut bin_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bin" | "--stock" | "-i" | "--in" => {
                bin_path = Some(PathBuf::from(next_arg(args, &mut i, "--bin")?))
            }
            arg if !arg.starts_with('-') => patch_paths.push(PathBuf::from(arg)),
            other => return Err(format!("unknown argument for check: {other}")),
        }
        i += 1;
    }

    if patch_paths.is_empty() {
        return Err("check requires at least one <patch.stp>".into());
    }
    let bin_path = bin_path.ok_or("check requires --bin <firmware.bin>")?;
    let firmware =
        fs::read(&bin_path).map_err(|e| format!("failed to read {}: {e}", bin_path.display()))?;

    println!(
        "Checking {} patch(es) against {}:",
        patch_paths.len(),
        bin_path.display()
    );
    let mut all_installed = true;
    for p in &patch_paths {
        let raw = fs::read(p).map_err(|e| format!("failed to read {}: {e}", p.display()))?;
        let patch = StpPatch::from_bytes(&raw)?;
        let rep = check_patch_in_firmware(&firmware, &patch)?;
        if !rep.status.is_installed() {
            all_installed = false;
        }
        print_check_report(&rep);
    }

    if all_installed {
        Ok(())
    } else {
        Err("one or more patches are not installed".into())
    }
}

fn cmd_remove(args: &[String]) -> Result<(), String> {
    let mut patch_paths: Vec<PathBuf> = Vec::new();
    let mut bin_path: Option<PathBuf> = None;
    let mut out_bin: Option<PathBuf> = None;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bin" | "-i" | "--in" => {
                bin_path = Some(PathBuf::from(next_arg(args, &mut i, "--bin")?))
            }
            "-o" | "--out" => out_bin = Some(PathBuf::from(next_arg(args, &mut i, "-o/--out")?)),
            "--force" => force = true,
            arg if !arg.starts_with('-') => patch_paths.push(PathBuf::from(arg)),
            other => return Err(format!("unknown argument for remove: {other}")),
        }
        i += 1;
    }

    if patch_paths.is_empty() {
        return Err("remove requires at least one <patch.stp>".into());
    }
    let bin_path = bin_path.ok_or("remove requires --bin <firmware.bin>")?;
    let out_bin = out_bin.ok_or("remove requires -o <out.bin>")?;

    let mut firmware =
        fs::read(&bin_path).map_err(|e| format!("failed to read {}: {e}", bin_path.display()))?;

    let mut patches = Vec::with_capacity(patch_paths.len());
    for p in &patch_paths {
        let raw = fs::read(p).map_err(|e| format!("failed to read {}: {e}", p.display()))?;
        patches.push(StpPatch::from_bytes(&raw)?);
    }

    let reports = remove_patches_from_buffer(&mut firmware, &patches, force)?;

    if let Some(parent) = out_bin.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out_bin, &firmware)
        .map_err(|e| format!("failed to write {}: {e}", out_bin.display()))?;

    println!(
        "Removed {} patch(es) from {} -> {}",
        reports.len(),
        bin_path.display(),
        out_bin.display()
    );
    for rep in &reports {
        print_check_report(rep);
    }

    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let mut patch_path: Option<PathBuf> = None;
    let mut stock_path: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            arg if !arg.starts_with('-') && patch_path.is_none() => {
                patch_path = Some(PathBuf::from(arg))
            }
            other => return Err(format!("unknown argument for inspect: {other}")),
        }
        i += 1;
    }

    let patch_path = patch_path.ok_or("inspect requires <patch.stp>")?;
    let raw = fs::read(&patch_path)
        .map_err(|e| format!("failed to read {}: {e}", patch_path.display()))?;
    let patch = StpPatch::from_bytes(&raw)?;

    let total_bytes: usize = patch.hunks.iter().map(|h| h.patch_bytes.len()).sum();
    println!("Patch:       {} ({})", patch.name, patch_path.display());
    println!("Format:      Scoom Patch (.stp) v{}", patch.version);
    println!("SW ID:       {}", patch.sw_id);
    println!(
        "Target Size: 0x{:x} ({} bytes)",
        patch.target_size, patch.target_size
    );
    println!("CRC32:       0x{:08x} (OK)", patch.payload_crc32);
    if let Some(meta) = &patch.reloc_meta {
        let code_mode = if !meta.code_cave.present {
            "none"
        } else if meta.code_cave.pinned {
            "pinned"
        } else {
            "auto-relocatable"
        };
        let cal_mode = if !meta.cal_cave.present {
            "none"
        } else if meta.cal_cave.pinned {
            "pinned"
        } else {
            "auto-relocatable"
        };
        println!(
            "Relocatable: yes (CODE={code_mode}, CAL={cal_mode}, {} reloc(s), {} symbol(s))",
            meta.relocs.len(),
            meta.symbols.len()
        );
    } else {
        println!("Relocatable: no (v1 fixed addresses)");
    }
    println!(
        "Hunks:       {} ({} bytes total)",
        patch.hunks.len(),
        total_bytes
    );

    let check_stock = stock_path.or_else(|| {
        let default = PathBuf::from(DEFAULT_STOCK);
        (patch.sw_id == "SC800S50" && default.is_file()).then_some(default)
    });
    if let Some(stock_path) = check_stock {
        let stock = fs::read(&stock_path)
            .map_err(|e| format!("failed to read stock {}: {e}", stock_path.display()))?;
        let mismatches = patch.verify_stock(&stock)?;
        if mismatches.is_empty() {
            println!("Stock Check: OK (all hunks match {})", stock_path.display());
        } else {
            println!("Stock Check: MISMATCH on hunk(s) {:?}", mismatches);
        }
    }

    println!();
    println!(
        "{:>3} {:>10} {:>12} {:8} {:>6} {:11} Diff",
        "#", "File Off", "TriCore Addr", "Region", "Len", "Kind"
    );
    println!("{}", "-".repeat(96));
    for (idx, h) in patch.hunks.iter().enumerate() {
        let (_, region) = file_offset_to_simos18_addr(h.offset).unwrap_or((h.address, "UNKNOWN"));
        println!(
            "{:3} 0x{:06x}   0x{:08x}   {:8} {:6} {:11} {} -> {}",
            idx,
            h.offset,
            h.address,
            region,
            h.patch_bytes.len(),
            h.kind.label(),
            fmt_hex(&h.orig_bytes, 8),
            fmt_hex(&h.patch_bytes, 8),
        );
    }

    if let Some(meta) = &patch.reloc_meta
        && !meta.symbols.is_empty()
    {
        println!();
        println!("Exported Symbols (at default placement):");
        for s in &meta.symbols {
            let base = match s.section {
                SectionId::CodeCave => meta.code_cave.default_address,
                SectionId::CalCave => meta.cal_cave.default_address,
            };
            let addr = base + s.offset;
            let file_off = simos18_addr_to_file_offset(addr).unwrap_or(0);
            println!(
                "  0x{addr:08x} (file 0x{file_off:06x}) {:18} {:>5}B  {}",
                s.section.label(),
                s.size,
                s.name
            );
        }
    }

    if !patch.cal_defs.is_empty() {
        let cal_base = patch
            .reloc_meta
            .as_ref()
            .filter(|m| m.cal_cave.present)
            .map(|m| m.cal_cave.default_address)
            .or_else(|| {
                patch
                    .hunks
                    .iter()
                    .find(|h| h.kind == HunkKind::CalCave)
                    .map(|h| h.address)
            });
        println!();
        println!(
            "Calibration Definitions ({} embedded for XDF/XML export):",
            patch.cal_defs.len()
        );
        for d in &patch.cal_defs {
            let loc = if d.cal_offset >= 0x8000_0000 {
                let off = simos18_addr_to_file_offset(d.cal_offset).unwrap_or(0);
                format!("0x{:08x} (file 0x{off:06x}, OEM)", d.cal_offset)
            } else {
                match cal_base {
                    Some(base) => {
                        let addr = base + d.cal_offset;
                        let off = simos18_addr_to_file_offset(addr).unwrap_or(0);
                        format!("0x{addr:08x} (file 0x{off:06x})")
                    }
                    None => format!("CAL+0x{:04x}", d.cal_offset),
                }
            };
            let dims = match d.kind {
                caldef::CalDefKind::Scalar => "1".to_string(),
                caldef::CalDefKind::Table1D => format!("{}", d.cols),
                caldef::CalDefKind::Table2D => format!("{}x{}", d.rows, d.cols),
            };
            println!(
                "  {loc} {:7} {:4} {:>5}  {} [{}]",
                d.kind.as_str(),
                d.data_type.as_str(),
                dims,
                d.name,
                d.units
            );
        }
    }

    Ok(())
}

fn cmd_create(args: &[String]) -> Result<(), String> {
    let mut modified_path: Option<PathBuf> = None;
    let mut stock_path: Option<PathBuf> = None;
    let mut out_stp: Option<PathBuf> = None;
    let mut name = String::from("custom_patch");
    let mut sw_id: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            "-o" | "--out" => out_stp = Some(PathBuf::from(next_arg(args, &mut i, "-o/--out")?)),
            "--name" => name = next_arg(args, &mut i, "--name")?,
            "--sw-id" => sw_id = Some(next_arg(args, &mut i, "--sw-id")?),
            arg if !arg.starts_with('-') && modified_path.is_none() => {
                modified_path = Some(PathBuf::from(arg))
            }
            other => return Err(format!("unknown argument for create: {other}")),
        }
        i += 1;
    }

    let modified_path = modified_path.ok_or("create requires <modified.bin>")?;
    let out_stp = out_stp.ok_or("create requires -o <out.stp>")?;
    let sw_id = sw_id.ok_or("create requires --sw-id <id> (e.g. SC800S50, SCGA050)")?;
    let stock_path = stock_path.unwrap_or_else(|| PathBuf::from(DEFAULT_STOCK));
    let stock = fs::read(&stock_path)
        .map_err(|e| format!("failed to read stock {}: {e}", stock_path.display()))?;
    let modified = fs::read(&modified_path)
        .map_err(|e| format!("failed to read {}: {e}", modified_path.display()))?;
    if stock.len() != modified.len() {
        return Err(format!(
            "size mismatch: stock=0x{:x}, modified=0x{:x}",
            stock.len(),
            modified.len()
        ));
    }

    let mut hunks = Vec::new();
    let mut i = 0usize;
    while i < stock.len() {
        if stock[i] != modified[i] {
            let start = i;
            while i < stock.len() && stock[i] != modified[i] {
                i += 1;
            }
            let offset = start as u32;
            let (address, _) = file_offset_to_simos18_addr(offset)?;
            hunks.push(StpHunk {
                kind: HunkKind::Raw,
                address,
                offset,
                orig_bytes: stock[start..i].to_vec(),
                patch_bytes: modified[start..i].to_vec(),
            });
        } else {
            i += 1;
        }
    }

    let patch = StpPatch {
        version: STP_VERSION_V1,
        flags: 0,
        target_size: stock.len() as u32,
        sw_id,
        name,
        payload_crc32: 0,
        hunks,
        reloc_meta: None,
        cal_defs: Vec::new(),
    };
    let raw = patch.to_bytes()?;
    let parsed = StpPatch::from_bytes(&raw)?;
    if let Some(parent) = out_stp.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out_stp, &raw).map_err(|e| e.to_string())?;
    println!(
        "Created {} ({} hunk(s), crc32=0x{:08x})",
        out_stp.display(),
        parsed.hunks.len(),
        parsed.payload_crc32
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        usage();
        return ExitCode::SUCCESS;
    }

    let result = match args[0].as_str() {
        "find-cave" => cmd_find_cave(&args[1..]),
        "pack" => cmd_pack(&args[1..]),
        "inject" => cmd_inject(&args[1..]),
        "check" => cmd_check(&args[1..]),
        "remove" => cmd_remove(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "create" => cmd_create(&args[1..]),
        other => Err(format!("unknown subcommand '{other}' (run with --help)")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reloc::{R_TRICORE_32ABS, R_TRICORE_HIADJ, R_TRICORE_LO2, StpReloc};

    #[test]
    fn test_tricore_call_and_ptr32_encoding() {
        // Verified against real Simos 18 S50 hook bytes:
        // call 0x8013256e from 0x800960d0 -> 6d 04 4f e2
        let (kind, bytes) = encode_tricore_hook("call", 0x8009_60d0, 0x8013_256e).unwrap();
        assert_eq!(kind, HunkKind::HookCall);
        assert_eq!(bytes, [0x6d, 0x04, 0x4f, 0xe2]);

        // ptr32 0x801fe3a4 -> a4 e3 1f 80
        let (kind, bytes) = encode_tricore_hook("ptr32", 0x8005_6240, 0x801f_e3a4).unwrap();
        assert_eq!(kind, HunkKind::HookPtr32);
        assert_eq!(bytes, [0xa4, 0xe3, 0x1f, 0x80]);
    }

    #[test]
    fn test_stp_v1_roundtrip_and_inject() {
        let mut firmware = vec![0x00u8; 0x40_0000];
        firmware[0x09_60d0..0x09_60d4].copy_from_slice(&[0x6d, 0xff, 0x28, 0x7b]);

        let patch = StpPatch {
            version: STP_VERSION_V1,
            flags: 0,
            target_size: firmware.len() as u32,
            sw_id: "SC800S50".into(),
            name: "unit_test_patch".into(),
            payload_crc32: 0,
            hunks: vec![
                StpHunk {
                    kind: HunkKind::HookCall,
                    address: 0x8009_60d0,
                    offset: 0x09_60d0,
                    orig_bytes: vec![0x6d, 0xff, 0x28, 0x7b],
                    patch_bytes: vec![0x6d, 0x04, 0x4f, 0xe2],
                },
                StpHunk {
                    kind: HunkKind::CodeCave,
                    address: 0x8013_1100,
                    offset: 0x13_1100,
                    orig_bytes: vec![0x00; 8],
                    patch_bytes: vec![1, 2, 3, 4, 5, 6, 7, 8],
                },
            ],
            reloc_meta: None,
            cal_defs: Vec::new(),
        };

        let raw = patch.to_bytes().unwrap();
        let decoded = StpPatch::from_bytes(&raw).unwrap();
        assert_eq!(decoded.name, "unit_test_patch");
        assert_eq!(decoded.version, STP_VERSION_V1);
        assert_eq!(decoded.hunks.len(), 2);

        inject_patches_into_buffer(&mut firmware, std::slice::from_ref(&decoded), false, false)
            .unwrap();
        assert_eq!(&firmware[0x09_60d0..0x09_60d4], &[0x6d, 0x04, 0x4f, 0xe2]);
        assert_eq!(&firmware[0x13_1100..0x13_1108], &[1, 2, 3, 4, 5, 6, 7, 8]);

        // Re-injecting the same patch without --force must fail stock verification
        assert!(inject_patches_into_buffer(&mut firmware, &[decoded], false, false).is_err());
    }

    #[test]
    fn test_stp_v2_dynamic_multi_patch_relocation_and_cal_stacking() {
        // Synthetic S50 image: active code everywhere except real ASW1 & CAL trailing caves
        let mut firmware = vec![0xAAu8; 0x40_0000];
        firmware[0x13_1012..0x13_FA00].fill(0x00); // ASW1 cave -> 0x80131100..0x8013FA00
        firmware[0x27_CB0E..0x27_FA00].fill(0x00); // CAL cave  -> 0x8087CD00..0x8087FA00
        // Two independent stock call hook sites
        let orig_hook_a = [0x6d, 0x11, 0x22, 0x33];
        let orig_hook_b = [0x6d, 0x44, 0x55, 0x66];
        firmware[0x09_60d0..0x09_60d4].copy_from_slice(&orig_hook_a);
        firmware[0x19_4b80..0x19_4b84].copy_from_slice(&orig_hook_b);

        // Both patches were independently compiled at the SAME default bases:
        // CODE_CAVE = 0x80131100, CAL_CAVE = 0x8087CD00!
        let make_reloc_patch = |name: &str, hook_addr: u32, hook_off: u32, orig_hk: [u8; 4]| {
            // Code: movh.a %a2, hi(cal+0); lea %a2, [%a2]lo(cal+0); ret
            let code_template = vec![
                0x91, 0x80, 0x08, 0x28, // movh.a %a2, ...
                0xd9, 0x22, 0x00, 0x0d, // lea %a2, [%a2]...
                0x00, 0x90, 0x00, 0x00, // ret + align
            ];
            // Cal: 32-bit pointer to code+0, followed by u32 magic 0xCAFEBABE
            let cal_template = vec![0x00, 0x11, 0x13, 0x80, 0xbe, 0xba, 0xfe, 0xca];
            let (_, default_hk) = encode_tricore_hook("call", hook_addr, 0x8013_1100).unwrap();

            let p = StpPatch {
                version: STP_VERSION_V2,
                flags: 0,
                target_size: firmware.len() as u32,
                sw_id: "SC800S50".into(),
                name: name.into(),
                payload_crc32: 0,
                hunks: vec![
                    StpHunk {
                        kind: HunkKind::HookCall,
                        address: hook_addr,
                        offset: hook_off,
                        orig_bytes: orig_hk.to_vec(),
                        patch_bytes: default_hk.to_vec(),
                    },
                    StpHunk {
                        kind: HunkKind::CodeCave,
                        address: 0x8013_1100,
                        offset: 0x13_1100,
                        orig_bytes: vec![0x00; code_template.len()],
                        patch_bytes: code_template,
                    },
                    StpHunk {
                        kind: HunkKind::CalCave,
                        address: 0x8087_CD00,
                        offset: 0x27_CD00,
                        orig_bytes: vec![0x00; cal_template.len()],
                        patch_bytes: cal_template,
                    },
                ],
                reloc_meta: Some(StpRelocMeta {
                    code_cave: StpCaveMeta {
                        present: true,
                        pinned: false,
                        align: 16,
                        default_address: 0x8013_1100,
                    },
                    cal_cave: StpCaveMeta {
                        present: true,
                        pinned: false,
                        align: 16,
                        default_address: 0x8087_CD00,
                    },
                    relocs: vec![
                        StpReloc {
                            section: SectionId::CodeCave,
                            r_type: R_TRICORE_HIADJ,
                            domain: RelocDomain::CalCave,
                            offset: 0x00,
                            addend_or_addr: 0x04,
                        },
                        StpReloc {
                            section: SectionId::CodeCave,
                            r_type: R_TRICORE_LO2,
                            domain: RelocDomain::CalCave,
                            offset: 0x04,
                            addend_or_addr: 0x04,
                        },
                        StpReloc {
                            section: SectionId::CalCave,
                            r_type: R_TRICORE_32ABS,
                            domain: RelocDomain::CodeCave,
                            offset: 0x00,
                            addend_or_addr: 0x00,
                        },
                    ],
                    symbols: vec![ExportedSymbol {
                        name: format!("{name}_cal"),
                        section: SectionId::CalCave,
                        offset: 0x04,
                        size: 4,
                    }],
                    hooks: vec![StpSymbolicHook {
                        kind: HunkKind::HookCall,
                        domain: RelocDomain::CodeCave,
                        hook_address: hook_addr,
                        target_offset_or_addr: 0,
                    }],
                }),
                cal_defs: Vec::new(),
            };
            // Verify full binary serialization roundtrip too!
            let bytes = p.to_bytes().unwrap();
            StpPatch::from_bytes(&bytes).unwrap()
        };

        let patch_a = make_reloc_patch("patch_a", 0x8009_60d0, 0x09_60d0, orig_hook_a);
        let patch_b = make_reloc_patch("patch_b", 0x8019_4b80, 0x19_4b80, orig_hook_b);

        // Without relocation (`no_reloc = true`), injecting both MUST collide at 0x131100!
        let mut scratch = firmware.clone();
        assert!(
            inject_patches_into_buffer(
                &mut scratch,
                &[patch_a.clone(), patch_b.clone()],
                true,
                false
            )
            .is_err()
        );

        // With dynamic relocation (`no_reloc = false`), patch_a lands at 0x80131100 / 0x8087CD00
        // and patch_b automatically shifts to 0x80131110 / 0x8087CD10!
        let placements =
            inject_patches_into_buffer(&mut firmware, &[patch_a, patch_b], false, false).unwrap();

        assert_eq!(placements[0].code_cave, Some((0x8013_1100, 12, false)));
        assert_eq!(placements[0].cal_cave, Some((0x8087_CD00, 8, false)));
        assert_eq!(placements[1].code_cave, Some((0x8013_1110, 12, true)));
        assert_eq!(placements[1].cal_cave, Some((0x8087_CD10, 8, true)));

        // Verify patch_b's hook at 0x80194B80 now calls 0x80131110 (not 0x80131100)!
        let (_, expected_hook_b) = encode_tricore_hook("call", 0x8019_4b80, 0x8013_1110).unwrap();
        assert_eq!(&firmware[0x19_4b80..0x19_4b84], &expected_hook_b);

        // Verify patch_b's CAL pointer at 0x27CD10 now points to 0x80131110!
        assert_eq!(
            &firmware[0x27_CD10..0x27_CD14],
            &0x8013_1110u32.to_le_bytes()
        );
    }

    #[test]
    fn test_dynamic_relocation_stpc_xdf_and_xml_export() {
        let mut firmware = vec![0xAAu8; 0x40_0000];
        firmware[0x13_1012..0x13_FA00].fill(0x00);
        firmware[0x27_CB0E..0x27_FA00].fill(0x00);
        let orig_hook_a = [0x6d, 0x11, 0x22, 0x33];
        let orig_hook_b = [0x6d, 0x44, 0x55, 0x66];
        firmware[0x09_60d0..0x09_60d4].copy_from_slice(&orig_hook_a);
        firmware[0x19_4b80..0x19_4b84].copy_from_slice(&orig_hook_b);

        let make_patch_with_cal = |name: &str, hook_addr: u32, hook_off: u32, orig_hk: [u8; 4]| {
            let code_template = vec![
                0x91, 0x80, 0x08, 0x28, 0xd9, 0x22, 0x00, 0x0d, 0x00, 0x90, 0x00, 0x00,
            ];
            let cal_template = vec![0x00, 0x11, 0x13, 0x80, 0xbe, 0xba, 0xfe, 0xca];
            let (_, default_hk) = encode_tricore_hook("call", hook_addr, 0x8013_1100).unwrap();

            let p = StpPatch {
                version: STP_VERSION_V2,
                flags: 0,
                target_size: firmware.len() as u32,
                sw_id: "SC800S50".into(),
                name: name.into(),
                payload_crc32: 0,
                hunks: vec![
                    StpHunk {
                        kind: HunkKind::HookCall,
                        address: hook_addr,
                        offset: hook_off,
                        orig_bytes: orig_hk.to_vec(),
                        patch_bytes: default_hk.to_vec(),
                    },
                    StpHunk {
                        kind: HunkKind::CodeCave,
                        address: 0x8013_1100,
                        offset: 0x13_1100,
                        orig_bytes: vec![0x00; code_template.len()],
                        patch_bytes: code_template,
                    },
                    StpHunk {
                        kind: HunkKind::CalCave,
                        address: 0x8087_CD00,
                        offset: 0x27_CD00,
                        orig_bytes: vec![0x00; cal_template.len()],
                        patch_bytes: cal_template,
                    },
                ],
                reloc_meta: Some(StpRelocMeta {
                    code_cave: StpCaveMeta {
                        present: true,
                        pinned: false,
                        align: 16,
                        default_address: 0x8013_1100,
                    },
                    cal_cave: StpCaveMeta {
                        present: true,
                        pinned: false,
                        align: 16,
                        default_address: 0x8087_CD00,
                    },
                    relocs: vec![
                        StpReloc {
                            section: SectionId::CodeCave,
                            r_type: R_TRICORE_HIADJ,
                            domain: RelocDomain::CalCave,
                            offset: 0x00,
                            addend_or_addr: 0x04,
                        },
                        StpReloc {
                            section: SectionId::CodeCave,
                            r_type: R_TRICORE_LO2,
                            domain: RelocDomain::CalCave,
                            offset: 0x04,
                            addend_or_addr: 0x04,
                        },
                    ],
                    symbols: vec![ExportedSymbol {
                        name: format!("{name}_cal"),
                        section: SectionId::CalCave,
                        offset: 0x04,
                        size: 4,
                    }],
                    hooks: vec![StpSymbolicHook {
                        kind: HunkKind::HookCall,
                        domain: RelocDomain::CodeCave,
                        hook_address: hook_addr,
                        target_offset_or_addr: 0,
                    }],
                }),
                cal_defs: vec![CalDef {
                    kind: caldef::CalDefKind::Scalar,
                    name: format!("{name} Scalar"),
                    description: "Unit test scalar".into(),
                    category: name.into(),
                    cal_offset: 0x04,
                    data_type: caldef::CalDataType::U32,
                    rows: 1,
                    cols: 1,
                    col_major: false,
                    units: "raw".into(),
                    equation: "X".into(),
                    decimals: 0,
                    min: None,
                    max: None,
                    x_axis: None,
                    y_axis: None,
                }],
            };

            let raw = p.to_bytes().unwrap();
            StpPatch::from_bytes(&raw).unwrap()
        };

        let pa = make_patch_with_cal("alpha", 0x8009_60d0, 0x09_60d0, orig_hook_a);
        let pb = make_patch_with_cal("beta", 0x8019_4b80, 0x19_4b80, orig_hook_b);
        assert_eq!(pa.cal_defs.len(), 1);
        assert_eq!(pb.cal_defs.len(), 1);

        let placements =
            inject_patches_into_buffer(&mut firmware, &[pa, pb], false, false).unwrap();
        let exports: Vec<ExportPatchPlacement> =
            placements.iter().map(PatchPlacement::to_export).collect();

        let xdf = generate_tunerpro_xdf(&exports, firmware.len() as u32).unwrap();
        assert!(xdf.contains("<title>alpha Scalar</title>"));
        assert!(xdf.contains("mmedaddress=\"0x27CD04\""));
        assert!(xdf.contains("<title>beta Scalar</title>"));
        assert!(xdf.contains("mmedaddress=\"0x27CD14\""));

        let xml = generate_patch_xml(&exports, firmware.len() as u32).unwrap();
        assert!(xml.contains("name=\"alpha Scalar\""));
        assert!(xml.contains("address=\"0x8087CD04\" file_offset=\"0x27CD04\""));
        assert!(xml.contains("name=\"beta Scalar\""));
        assert!(xml.contains("address=\"0x8087CD14\" file_offset=\"0x27CD14\""));
    }

    #[test]
    fn test_decode_tricore_hook_roundtrip() {
        for (kind_str, pc, target) in [
            ("call", 0x8009_60d0u32, 0x8013_256eu32),
            ("call", 0x8019_4b80, 0x8013_1100), // negative displacement
            ("j", 0x8019_4b94, 0x8013_1112),
            ("ptr32", 0x8005_6240, 0x801f_e3a4),
        ] {
            let (kind, bytes) = encode_tricore_hook(kind_str, pc, target).unwrap();
            assert_eq!(decode_tricore_hook(kind, pc, bytes), Some(target));
        }
    }

    #[test]
    fn test_check_and_remove_relocated_stacked_v2_patches_restores_exact_stock() {
        let mut stock = vec![0xAAu8; 0x40_0000];
        stock[0x13_1012..0x13_FA00].fill(0x00);
        stock[0x27_CB0E..0x27_FA00].fill(0x00);
        let orig_hook_a = [0x6d, 0x11, 0x22, 0x33];
        let orig_hook_b = [0x6d, 0x44, 0x55, 0x66];
        stock[0x09_60d0..0x09_60d4].copy_from_slice(&orig_hook_a);
        stock[0x19_4b80..0x19_4b84].copy_from_slice(&orig_hook_b);

        let make_patch = |name: &str, hook_addr: u32, hook_off: u32, orig_hk: [u8; 4]| {
            let code_template = vec![
                0x91, 0x80, 0x08, 0x28, // movh.a %a2, ...
                0xd9, 0x22, 0x00, 0x0d, // lea %a2, [%a2]...
                0x00, 0x90, 0x00, 0x00, // ret + pad
            ];
            let cal_template = vec![0x00, 0x11, 0x13, 0x80, 0xbe, 0xba, 0xfe, 0xca];
            let (_, default_hk) = encode_tricore_hook("call", hook_addr, 0x8013_1100).unwrap();
            let p = StpPatch {
                version: STP_VERSION_V2,
                flags: 0,
                target_size: stock.len() as u32,
                sw_id: "SC800S50".into(),
                name: name.into(),
                payload_crc32: 0,
                hunks: vec![
                    StpHunk {
                        kind: HunkKind::HookCall,
                        address: hook_addr,
                        offset: hook_off,
                        orig_bytes: orig_hk.to_vec(),
                        patch_bytes: default_hk.to_vec(),
                    },
                    StpHunk {
                        kind: HunkKind::CodeCave,
                        address: 0x8013_1100,
                        offset: 0x13_1100,
                        orig_bytes: vec![0x00; code_template.len()],
                        patch_bytes: code_template,
                    },
                    StpHunk {
                        kind: HunkKind::CalCave,
                        address: 0x8087_CD00,
                        offset: 0x27_CD00,
                        orig_bytes: vec![0x00; cal_template.len()],
                        patch_bytes: cal_template,
                    },
                ],
                reloc_meta: Some(StpRelocMeta {
                    code_cave: StpCaveMeta {
                        present: true,
                        pinned: false,
                        align: 16,
                        default_address: 0x8013_1100,
                    },
                    cal_cave: StpCaveMeta {
                        present: true,
                        pinned: false,
                        align: 16,
                        default_address: 0x8087_CD00,
                    },
                    relocs: vec![
                        StpReloc {
                            section: SectionId::CodeCave,
                            r_type: R_TRICORE_HIADJ,
                            domain: RelocDomain::CalCave,
                            offset: 0x00,
                            addend_or_addr: 0x04,
                        },
                        StpReloc {
                            section: SectionId::CodeCave,
                            r_type: R_TRICORE_LO2,
                            domain: RelocDomain::CalCave,
                            offset: 0x04,
                            addend_or_addr: 0x04,
                        },
                        StpReloc {
                            section: SectionId::CalCave,
                            r_type: R_TRICORE_32ABS,
                            domain: RelocDomain::CodeCave,
                            offset: 0x00,
                            addend_or_addr: 0x00,
                        },
                    ],
                    symbols: vec![],
                    hooks: vec![StpSymbolicHook {
                        kind: HunkKind::HookCall,
                        domain: RelocDomain::CodeCave,
                        hook_address: hook_addr,
                        target_offset_or_addr: 0,
                    }],
                }),
                cal_defs: Vec::new(),
            };
            StpPatch::from_bytes(&p.to_bytes().unwrap()).unwrap()
        };

        let patch_a = make_patch("patch_a", 0x8009_60d0, 0x09_60d0, orig_hook_a);
        let patch_b = make_patch("patch_b", 0x8019_4b80, 0x19_4b80, orig_hook_b);

        // 1. On stock: both must report NotInstalled
        assert_eq!(
            check_patch_in_firmware(&stock, &patch_a).unwrap().status,
            PatchStatus::NotInstalled
        );
        assert_eq!(
            check_patch_in_firmware(&stock, &patch_b).unwrap().status,
            PatchStatus::NotInstalled
        );

        // 2. Stack both patches (patch_b relocates to 0x80131110 / 0x8087CD10)
        let mut firmware = stock.clone();
        inject_patches_into_buffer(
            &mut firmware,
            &[patch_a.clone(), patch_b.clone()],
            false,
            false,
        )
        .unwrap();

        let rep_a = check_patch_in_firmware(&firmware, &patch_a).unwrap();
        let rep_b = check_patch_in_firmware(&firmware, &patch_b).unwrap();
        assert_eq!(rep_a.status, PatchStatus::Installed);
        assert_eq!(rep_a.code_cave, Some((0x8013_1100, 12, false)));
        assert_eq!(rep_a.cal_cave, Some((0x8087_CD00, 8, false)));

        assert_eq!(rep_b.status, PatchStatus::Installed);
        assert_eq!(rep_b.code_cave, Some((0x8013_1110, 12, true)));
        assert_eq!(rep_b.cal_cave, Some((0x8087_CD10, 8, true)));

        // 3. Simulate a tuner editing patch_b's CAL_CAVE bytes in TunerPro
        firmware[0x27_CD14] ^= 0xFF;
        let rep_b_tuned = check_patch_in_firmware(&firmware, &patch_b).unwrap();
        assert_eq!(rep_b_tuned.status, PatchStatus::InstalledCalModified);

        // 4. Remove ONLY relocated patch_b -> patch_a remains Installed!
        remove_patches_from_buffer(&mut firmware, std::slice::from_ref(&patch_b), false).unwrap();
        assert_eq!(
            check_patch_in_firmware(&firmware, &patch_b).unwrap().status,
            PatchStatus::NotInstalled
        );
        assert_eq!(
            check_patch_in_firmware(&firmware, &patch_a).unwrap().status,
            PatchStatus::Installed
        );

        // 5. Removing patch_b again must fail cleanly
        assert!(
            remove_patches_from_buffer(&mut firmware, std::slice::from_ref(&patch_b), false)
                .is_err()
        );

        // 6. Remove patch_a -> firmware is byte-for-byte identical to original stock!
        remove_patches_from_buffer(&mut firmware, std::slice::from_ref(&patch_a), false).unwrap();
        assert_eq!(firmware, stock);
    }

    #[test]
    fn test_real_swg_and_multimap_stp_stacking_both_orders_if_present() {
        let stock_path = Path::new("../../firmware/stock/5G0906259L__0002.bin");
        let swg_path = Path::new("../../patches/swg.stp");
        let mm_path = Path::new("../../patches/multimap.stp");
        if !stock_path.is_file() || !swg_path.is_file() || !mm_path.is_file() {
            return;
        }

        let stock = fs::read(stock_path).unwrap();
        let swg = StpPatch::from_bytes(&fs::read(swg_path).unwrap()).unwrap();
        let mm = StpPatch::from_bytes(&fs::read(mm_path).unwrap()).unwrap();

        for order in [
            &[swg.clone(), mm.clone()][..],
            &[mm.clone(), swg.clone()][..],
        ] {
            let mut fw = stock.clone();
            let placements = inject_patches_into_buffer(&mut fw, order, false, false).unwrap();
            let cal_syms: Vec<&PlacedSymbol> = placements
                .iter()
                .flat_map(|p| p.symbols.iter())
                .filter(|s| s.section == SectionId::CalCave)
                .collect();
            assert_eq!(cal_syms.len(), 1);
            assert_eq!(cal_syms[0].name, "MULTIMAP_CAL");
            assert_eq!(cal_syms[0].size, 1896);

            // Verify initial X-axis (2000..=7500 RPM) and Y-axis (0..=7 gear) in placed CAL_CAVE
            let cal_off = cal_syms[0].file_offset as usize;
            let first_rpm = u16::from_le_bytes([fw[cal_off + 0x0A], fw[cal_off + 0x0B]]);
            let last_rpm = u16::from_le_bytes([fw[cal_off + 0x20], fw[cal_off + 0x21]]);
            let first_gear = u16::from_le_bytes([fw[cal_off + 0x22], fw[cal_off + 0x23]]);
            let last_gear = u16::from_le_bytes([fw[cal_off + 0x30], fw[cal_off + 0x31]]);
            let first_put_sp = u16::from_le_bytes([fw[cal_off + 0x32], fw[cal_off + 0x33]]);
            assert_eq!((first_rpm, last_rpm), (2000, 7500));
            assert_eq!((first_gear, last_gear), (0, 7));
            assert_eq!(first_put_sp, 48_241);

            assert_eq!(
                check_patch_in_firmware(&fw, &swg).unwrap().status,
                PatchStatus::Installed
            );
            assert_eq!(
                check_patch_in_firmware(&fw, &mm).unwrap().status,
                PatchStatus::Installed
            );

            remove_patches_from_buffer(&mut fw, order, false).unwrap();
            assert_eq!(fw, stock);
        }
    }

    #[test]
    fn test_resolve_oem_cal_defs_without_cal_cave_and_stpc_roundtrip() {
        let json = r#"{
            "name": "swg_oem_test",
            "sw_id": "SC800S50",
            "cal_defs": [
                {
                    "id": "swg_x_rpm",
                    "kind": "table1d",
                    "name": "SWG X-Axis: Engine Speed (n)",
                    "category": "Simple Wastegate (SWG)",
                    "address": "0xA08196FC",
                    "type": "u16",
                    "count": 16,
                    "units": "RPM"
                },
                {
                    "id": "swg_y_put_sp",
                    "kind": "table1d",
                    "name": "SWG Y-Axis: Boost Setpoint (put_sp)",
                    "category": "Simple Wastegate (SWG)",
                    "address": "0xA081974A",
                    "type": "u16",
                    "count": 10,
                    "units": "hPa",
                    "equation": "X/12.060177"
                },
                {
                    "kind": "table2d",
                    "name": "SWG Precontrol VVL 0 (ip_fac_bpa_sp[0])",
                    "category": "Simple Wastegate (SWG)",
                    "address": "0xA08199F6",
                    "type": "u16",
                    "rows": 10,
                    "cols": 16,
                    "major_order": "col",
                    "units": "-",
                    "equation": "(X-32768)/16384",
                    "x_axis": "swg_x_rpm",
                    "y_axis": "swg_y_put_sp"
                }
            ]
        }"#;
        let m = manifest::parse_manifest_str(json).unwrap();
        let defs = resolve_manifest_cal_defs(&m.cal_defs, None, 0, None, &HashMap::new()).unwrap();
        assert_eq!(defs.len(), 3);
        assert_eq!(defs[0].cal_offset, 0xA081_96FC);
        assert_eq!(defs[2].cal_offset, 0xA081_99F6);
        assert!(defs[2].col_major);
        assert_eq!(defs[2].x_axis.as_ref().unwrap().cal_offset, 0xA081_96FC);
        assert_eq!(defs[2].y_axis.as_ref().unwrap().cal_offset, 0xA081_974A);

        let patch = StpPatch {
            version: STP_VERSION_V2,
            flags: 0,
            target_size: 0x40_0000,
            sw_id: "SC800S50".into(),
            name: "swg_oem_test".into(),
            payload_crc32: 0,
            hunks: vec![],
            reloc_meta: None,
            cal_defs: defs,
        };
        let raw = patch.to_bytes().unwrap();
        let decoded = StpPatch::from_bytes(&raw).unwrap();
        assert_eq!(decoded.version, STP_VERSION_V2);
        assert_eq!(decoded.cal_defs.len(), 3);

        // Reject relative cal_def when CAL_CAVE is absent
        let rel_json = r#"{
            "name": "bad_rel",
            "sw_id": "SC800S50",
            "cal_defs": [
                { "kind": "scalar", "name": "Rel", "offset": "0x0", "type": "u8" }
            ]
        }"#;
        let rm = manifest::parse_manifest_str(rel_json).unwrap();
        let err =
            resolve_manifest_cal_defs(&rm.cal_defs, None, 0, None, &HashMap::new()).unwrap_err();
        assert!(err.contains("CAL_CAVE"), "got: {err}");
    }
}
