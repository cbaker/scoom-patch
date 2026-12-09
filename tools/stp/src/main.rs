//! `stp` — Scoom Patch (`.stp`) packer, inspector, and Simos 18 firmware injector.
//!
//! Subcommands:
//!   stp pack    <patch.json> --code-bin <file> [--cal-bin <file>] [--symbols <nm.sym>]
//!                            [--stock <stock.bin>] -o <out.stp> [--out-bin <patched.bin>]
//!   stp inject  <patch.stp> [more.stp ...] [--stock <stock.bin>] -o <out.bin> [--force]
//!   stp inspect <patch.stp> [--stock <stock.bin>]
//!   stp create  <modified.bin> [--stock <stock.bin>] --name <name> [--sw-id <id>] -o <out.stp>

mod format;
mod manifest;

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use format::{
    HunkKind, STP_VERSION, StpHunk, StpPatch, encode_tricore_hook, file_offset_to_simos18_addr,
    simos18_addr_to_file_offset,
};
use manifest::{CaveSpec, load_manifest, parse_nm_symbols};

const DEFAULT_STOCK: &str = "firmware/stock/5G0906259L__0002.bin";

fn usage() {
    eprintln!(
        "\
stp — Scoom Patch (.stp) packer, inspector, and Simos 18 firmware injector

USAGE:
    stp pack <patch.json> --code-bin <bin> [--cal-bin <bin>] [--symbols <sym>]
             [--stock <stock.bin>] -o <out.stp> [--out-bin <patched.bin>] [--force]

    stp inject <patch.stp> [patch2.stp ...] [--stock <stock.bin>] -o <out.bin> [--force]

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

fn add_cave_hunk(
    hunks: &mut Vec<StpHunk>,
    stock: &[u8],
    spec: &Option<CaveSpec>,
    bin_path: Option<&Path>,
    kind: HunkKind,
    force: bool,
) -> Result<(), String> {
    let Some(path) = bin_path else { return Ok(()) };
    if !path.is_file() {
        return Ok(());
    }
    let payload = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    if payload.is_empty() {
        return Ok(());
    }
    let spec = spec
        .as_ref()
        .ok_or_else(|| format!("manifest is missing cave definition for {}", kind.label()))?;
    if payload.len() > spec.max_size as usize {
        return Err(format!(
            "{} payload ({}B) exceeds manifest max_size (0x{:x}B)",
            kind.label(),
            payload.len(),
            spec.max_size
        ));
    }
    let offset = simos18_addr_to_file_offset(spec.address)?;
    let start = offset as usize;
    let end = start + payload.len();
    if end > stock.len() {
        return Err(format!(
            "{} at 0x{:08x} extends past end of stock binary",
            kind.label(),
            spec.address
        ));
    }
    let orig = stock[start..end].to_vec();
    if !force && !orig.iter().all(|&b| b == 0x00 || b == 0xFF) {
        return Err(format!(
            "{} destination 0x{:08x}..0x{:08x} is not blank in stock (pass --force to override)",
            kind.label(),
            spec.address,
            spec.address + payload.len() as u32
        ));
    }
    hunks.push(StpHunk {
        kind,
        address: spec.address,
        offset,
        orig_bytes: orig,
        patch_bytes: payload,
    });
    Ok(())
}

fn cmd_pack(args: &[String]) -> Result<(), String> {
    let mut manifest_path: Option<PathBuf> = None;
    let mut code_bin: Option<PathBuf> = None;
    let mut cal_bin: Option<PathBuf> = None;
    let mut sym_path: Option<PathBuf> = None;
    let mut stock_path: Option<PathBuf> = None;
    let mut out_stp: Option<PathBuf> = None;
    let mut out_bin: Option<PathBuf> = None;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--code-bin" => code_bin = Some(PathBuf::from(next_arg(args, &mut i, "--code-bin")?)),
            "--cal-bin" => cal_bin = Some(PathBuf::from(next_arg(args, &mut i, "--cal-bin")?)),
            "--symbols" => sym_path = Some(PathBuf::from(next_arg(args, &mut i, "--symbols")?)),
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            "-o" | "--out-stp" => {
                out_stp = Some(PathBuf::from(next_arg(args, &mut i, "-o/--out-stp")?))
            }
            "--out-bin" => out_bin = Some(PathBuf::from(next_arg(args, &mut i, "--out-bin")?)),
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

    let symbols: HashMap<String, u32> = match &sym_path {
        Some(p) if p.is_file() => parse_nm_symbols(p)?,
        _ => HashMap::new(),
    };

    let mut hunks = Vec::new();
    add_cave_hunk(
        &mut hunks,
        &stock,
        &manifest.code_cave,
        code_bin.as_deref(),
        HunkKind::CodeCave,
        force,
    )?;
    add_cave_hunk(
        &mut hunks,
        &stock,
        &manifest.cal_cave,
        cal_bin.as_deref(),
        HunkKind::CalCave,
        force,
    )?;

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
        let orig = stock[start..start + encoded.len()].to_vec();
        hunks.push(StpHunk {
            kind,
            address: hook.address,
            offset,
            orig_bytes: orig,
            patch_bytes: encoded.to_vec(),
        });
    }

    if hunks.is_empty() {
        return Err("no hunks generated (provide --code-bin, --cal-bin, or enabled hooks)".into());
    }

    let patch = StpPatch {
        version: STP_VERSION,
        flags: 0,
        target_size: stock.len() as u32,
        sw_id: manifest.sw_id,
        name: manifest.name,
        payload_crc32: 0,
        hunks,
    };

    let raw = patch.to_bytes()?;
    let parsed = StpPatch::from_bytes(&raw)?;
    if let Some(parent) = out_stp.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&out_stp, &raw).map_err(|e| format!("failed to write {}: {e}", out_stp.display()))?;

    let total_bytes: usize = parsed.hunks.iter().map(|h| h.patch_bytes.len()).sum();
    println!(
        "Packed '{}' ({} hunk(s), {} bytes, crc32=0x{:08x}) -> {}",
        parsed.name,
        parsed.hunks.len(),
        total_bytes,
        parsed.payload_crc32,
        out_stp.display()
    );

    if let Some(bin_out) = out_bin {
        let mut firmware = stock;
        inject_patches_into_buffer(&mut firmware, &[parsed], force)?;
        if let Some(parent) = bin_out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&bin_out, &firmware)
            .map_err(|e| format!("failed to write {}: {e}", bin_out.display()))?;
        println!("Injected patched firmware -> {}", bin_out.display());
    }

    Ok(())
}

/// Inject one or more `.stp` patches into `firmware`, checking stock bytes and cross-patch overlaps.
fn inject_patches_into_buffer(
    firmware: &mut [u8],
    patches: &[StpPatch],
    force: bool,
) -> Result<(), String> {
    let mut claimed: Vec<(u32, u32, String)> = Vec::new();

    for patch in patches {
        let mismatches = patch.verify_stock(firmware)?;
        if !mismatches.is_empty() && !force {
            return Err(format!(
                "patch '{}' stock mismatch on hunk(s) {:?} (use --force to override)",
                patch.name, mismatches
            ));
        }

        for h in &patch.hunks {
            let start = h.offset;
            let end = h.offset + h.patch_bytes.len() as u32;
            for (c_start, c_end, owner) in &claimed {
                if start < *c_end && *c_start < end {
                    return Err(format!(
                        "hunk collision at 0x{start:06x}..0x{end:06x} between '{}' and '{}'",
                        owner, patch.name
                    ));
                }
            }
            claimed.push((start, end, patch.name.clone()));
        }
    }

    for patch in patches {
        for h in &patch.hunks {
            let start = h.offset as usize;
            let end = start + h.patch_bytes.len();
            firmware[start..end].copy_from_slice(&h.patch_bytes);
        }
    }
    Ok(())
}

fn cmd_inject(args: &[String]) -> Result<(), String> {
    let mut patch_paths: Vec<PathBuf> = Vec::new();
    let mut stock_path: Option<PathBuf> = None;
    let mut out_bin: Option<PathBuf> = None;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--stock" => stock_path = Some(PathBuf::from(next_arg(args, &mut i, "--stock")?)),
            "-o" | "--out" => out_bin = Some(PathBuf::from(next_arg(args, &mut i, "-o/--out")?)),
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

    inject_patches_into_buffer(&mut firmware, &patches, force)?;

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
        version: STP_VERSION,
        flags: 0,
        target_size: stock.len() as u32,
        sw_id,
        name,
        payload_crc32: 0,
        hunks,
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
        "pack" => cmd_pack(&args[1..]),
        "inject" => cmd_inject(&args[1..]),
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
    fn test_stp_roundtrip_and_inject() {
        let mut firmware = vec![0x00u8; 0x40_0000];
        firmware[0x09_60d0..0x09_60d4].copy_from_slice(&[0x6d, 0xff, 0x28, 0x7b]);

        let patch = StpPatch {
            version: STP_VERSION,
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
        };

        let raw = patch.to_bytes().unwrap();
        let decoded = StpPatch::from_bytes(&raw).unwrap();
        assert_eq!(decoded.name, "unit_test_patch");
        assert_eq!(decoded.hunks.len(), 2);

        inject_patches_into_buffer(&mut firmware, std::slice::from_ref(&decoded), false).unwrap();
        assert_eq!(&firmware[0x09_60d0..0x09_60d4], &[0x6d, 0x04, 0x4f, 0xe2]);
        assert_eq!(&firmware[0x13_1100..0x13_1108], &[1, 2, 3, 4, 5, 6, 7, 8]);

        // Re-injecting the same patch without --force must fail stock verification
        assert!(inject_patches_into_buffer(&mut firmware, &[decoded], false).is_err());
    }
}
