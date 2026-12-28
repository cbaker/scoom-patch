//! Safe flash-cave discovery and multi-patch free-space allocator for Simos 18 / 18.10.
//!
//! Never scans a 4 MiB TC1791 dump blindly: large blank (`0x00`/`0xFF`) regions exist in
//! SBOOT (`0x80000000..`), CBOOT, and unmapped trailing PFLASH1 (`0x80900000..` on 3 MiB
//! logical images). Instead, [`partitions_for_sw_id`] whitelists verified ASW and CAL
//! partitions per ECU generation and enforces signature-trailer, head/tail, alignment,
//! minimum-size, and TriCore ±16 MiB PC-relative branch-reach guards.

use crate::format::{StpPatch, simos18_addr_to_file_offset};

/// Default uninitialized DSPR scratch window emitted into generated linker scripts.
pub const DEFAULT_PATCH_RAM_ORIGIN: u32 = 0xD003_F000;
pub const DEFAULT_PATCH_RAM_LENGTH: u32 = 0x0000_1000;

/// A RAM region reserved for external community tooling that `patch_ram` / `.patch_ram` / `.bss`
/// must never overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReservedRamRegion {
    pub name: &'static str,
    pub start_addr: u32,
    /// Exclusive upper bound.
    pub end_addr: u32,
    pub reason: &'static str,
}

/// RAM ranges reserved for external community tooling that `patch_ram` / `.patch_ram` / `.bss`
/// must never overlap.
pub const RESERVED_PATCH_RAM_REGIONS: &[ReservedRamRegion] = &[
    ReservedRamRegion {
        name: "SIMOSTOOLS_VW_FLASH_HSL",
        start_addr: 0xB001_E700,
        end_addr: 0xB001_FF00,
        reason: "SimosTools (UDSlog.kt) and VW_Flash (simos_hsl.py) hardcode 0xB001E700 for UDS 0x3E HSL descriptor lists (uncached LMU window up to OEM 0xB001FF00)",
    },
    ReservedRamRegion {
        name: "SIMOSTOOLS_VW_FLASH_HSL_CACHED",
        start_addr: 0x9001_E700,
        end_addr: 0x9001_FF00,
        reason: "Cached TC1791 LMU mirror of SimosTools/VW_Flash HSL RAM (0xB001E700..0xB001FF00)",
    },
];

/// Validate that `[start_addr, start_addr + size)` does not overflow `u32` or overlap any entry
/// in [`RESERVED_PATCH_RAM_REGIONS`].
pub fn validate_patch_ram(start_addr: u32, size: u32) -> Result<(), String> {
    if size == 0 {
        return Ok(());
    }
    let end_addr = start_addr
        .checked_add(size)
        .ok_or_else(|| format!("patch_ram range 0x{start_addr:08X} + 0x{size:X} overflows u32"))?;
    for region in RESERVED_PATCH_RAM_REGIONS {
        if start_addr < region.end_addr && end_addr > region.start_addr {
            return Err(format!(
                "patch_ram 0x{start_addr:08X}..0x{end_addr:08X} overlaps reserved region '{}' (0x{:08X}..0x{:08X}): {}",
                region.name, region.start_addr, region.end_addr, region.reason
            ));
        }
    }
    Ok(())
}

/// Minimum usable size (after guards and alignment) for an auto-detected flash cave.
/// Filters out small all-zero OEM lookup tables inside active ASW/CAL.
pub const DEFAULT_MIN_CAVE_SIZE: u32 = 0x0000_0400; // 1 KiB

/// TriCore `call` / `j` signed 24-bit halfword displacement range (±16 MiB).
const TRICORE_REL24_MIN_DELTA: i64 = -(1 << 24);
const TRICORE_REL24_MAX_DELTA: i64 = (1 << 24) - 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaveKind {
    Code,
    Cal,
}

impl CaveKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Code => "CODE_CAVE",
            Self::Cal => "CAL_CAVE",
        }
    }
}

/// A whitelisted Simos 18 / 18.10 flash partition eligible for cave scanning.
#[derive(Debug, Clone, Copy)]
pub struct FlashPartition {
    pub name: &'static str,
    pub kind: CaveKind,
    /// Cached TC1791 start address (`0x80xxxxxx`).
    pub start_addr: u32,
    /// Cached TC1791 exclusive end address (`0x80xxxxxx`).
    pub end_addr: u32,
    /// Bytes reserved at the end of the partition for RSA signature / CRC / block footer
    /// (e.g. `0x600` protects `0xXXFA00..0xXXFFFF`).
    pub trailer_guard: u32,
    /// Lower priority number is preferred first.
    pub priority: u8,
}

impl FlashPartition {
    /// Exclusive upper bound eligible for cave allocation (stops before block trailer).
    pub const fn usable_end_addr(self) -> u32 {
        self.end_addr.saturating_sub(self.trailer_guard)
    }
}

/// Simos 18.1 / 18.4 / 18.6 (`SC8*`, e.g. `SC800S50` / `5G0906259L__0002`) partition whitelist.
///
/// Explicitly excludes:
/// - `0x80000000..0x8001C000` (SBOOT / HSM — blanked in OBD reads)
/// - `0x8001C000..0x80040000` (CBOOT — customer bootloader)
/// - `0x80900000..0x80A00000` (unmapped/unflashed trailing 1 MiB padding on 3 MiB logical dumps)
pub const SIMOS18_1_PARTITIONS: &[FlashPartition] = &[
    FlashPartition {
        name: "ASW1",
        kind: CaveKind::Code,
        start_addr: 0x8004_0000,
        end_addr: 0x8014_0000,
        trailer_guard: 0x0600,
        priority: 1,
    },
    FlashPartition {
        name: "ASW2",
        kind: CaveKind::Code,
        start_addr: 0x8014_0000,
        end_addr: 0x8020_0000,
        trailer_guard: 0x0600,
        priority: 2,
    },
    FlashPartition {
        name: "ASW3",
        kind: CaveKind::Code,
        start_addr: 0x8088_0000,
        end_addr: 0x8090_0000,
        trailer_guard: 0x0600,
        priority: 3,
    },
    FlashPartition {
        name: "CAL",
        kind: CaveKind::Cal,
        start_addr: 0x8080_0000,
        end_addr: 0x8088_0000,
        trailer_guard: 0x0600,
        priority: 1,
    },
];

/// Simos 18.10 (`SCG*`, e.g. `SCGA050` / `SCGA0531`) partition whitelist.
///
/// Explicitly excludes:
/// - `0x80000000..0x80020000` (SBOOT / HSM)
/// - `0x80800000..0x80820000` (CBOOT moved to start of PFLASH1 on Simos 18.10)
pub const SIMOS18_10_PARTITIONS: &[FlashPartition] = &[
    FlashPartition {
        name: "ASW1",
        kind: CaveKind::Code,
        start_addr: 0x8002_0000,
        end_addr: 0x8010_0000,
        trailer_guard: 0x0600,
        priority: 1,
    },
    FlashPartition {
        name: "ASW2",
        kind: CaveKind::Code,
        start_addr: 0x8010_0000,
        end_addr: 0x8020_0000,
        trailer_guard: 0x0600,
        priority: 2,
    },
    FlashPartition {
        name: "ASW3",
        kind: CaveKind::Code,
        start_addr: 0x808C_0000,
        end_addr: 0x80A0_0000,
        trailer_guard: 0x0600,
        priority: 3,
    },
    FlashPartition {
        name: "CAL",
        kind: CaveKind::Cal,
        start_addr: 0x8082_0000,
        end_addr: 0x808C_0000,
        trailer_guard: 0x0600,
        priority: 1,
    },
];

/// Look up the verified flash partition whitelist for a software ID prefix.
pub fn partitions_for_sw_id(sw_id: &str) -> Result<&'static [FlashPartition], String> {
    let upper = sw_id.trim().to_ascii_uppercase();
    if upper.starts_with("SC8") {
        Ok(SIMOS18_1_PARTITIONS)
    } else if upper.starts_with("SCG") {
        Ok(SIMOS18_10_PARTITIONS)
    } else {
        Err(format!(
            "unknown Simos 18 generation for sw_id '{sw_id}' \
             (expected 'SC8*' for Simos 18.1/18.6 or 'SCG*' for Simos 18.10; \
             specify explicit cave addresses in patch.json to override)"
        ))
    }
}

/// Guard and alignment settings for flash cave scanning.
#[derive(Debug, Clone, Copy)]
pub struct ScanConfig {
    /// Bytes skipped after the last non-blank byte in ASW partitions (`0x80` = 128 B).
    pub code_head_guard: u32,
    /// Bytes skipped after the last non-blank byte in CAL partitions (`0x100` = 256 B,
    /// protecting zero-tailed OEM calibration tables).
    pub cal_head_guard: u32,
    /// Bytes skipped before a following non-blank byte when a blank run ends mid-partition.
    pub mid_partition_tail_guard: u32,
    /// Start/end alignment for discovered caves (`0x100` = 256-byte boundary).
    pub cave_align: u32,
    /// Minimum usable cave size after guards and alignment.
    pub min_size: u32,
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            code_head_guard: 0x0080,
            cal_head_guard: 0x0100,
            mid_partition_tail_guard: 0x0040,
            cave_align: 0x0100,
            min_size: DEFAULT_MIN_CAVE_SIZE,
        }
    }
}

/// A discovered, guard-trimmed free flash block inside a whitelisted partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredCave {
    pub partition: &'static str,
    pub kind: CaveKind,
    pub priority: u8,
    pub address: u32,
    pub file_offset: u32,
    pub size: u32,
    pub fill_byte: u8,
    /// True if the raw blank run reaches the partition's signature-trailer ceiling.
    pub is_trailing: bool,
}

impl DiscoveredCave {
    pub const fn end_address(&self) -> u32 {
        self.address + self.size
    }
}

#[inline]
pub const fn align_up(val: u32, align: u32) -> u32 {
    if align <= 1 {
        return val;
    }
    let rem = val % align;
    if rem == 0 { val } else { val + (align - rem) }
}

#[inline]
pub const fn align_down(val: u32, align: u32) -> u32 {
    if align <= 1 {
        return val;
    }
    val - (val % align)
}

/// Check whether a TriCore 32-bit `call` or `j` at `hook_pc` can reach every halfword
/// inside `[cave_start, cave_end)`.
pub fn tricore_rel24_reachable(hook_pc: u32, cave_start: u32, cave_end: u32) -> bool {
    let last_target = cave_end.saturating_sub(2);
    for target in [cave_start, last_target] {
        let delta = (target as i64) - (hook_pc as i64);
        if (delta & 1) != 0 || !(TRICORE_REL24_MIN_DELTA..=TRICORE_REL24_MAX_DELTA).contains(&delta)
        {
            return false;
        }
    }
    true
}

/// Scan `firmware` for safe free caves across the whitelisted partitions for `sw_id`.
pub fn scan_caves(
    firmware: &[u8],
    sw_id: &str,
    cfg: ScanConfig,
) -> Result<Vec<DiscoveredCave>, String> {
    let partitions = partitions_for_sw_id(sw_id)?;
    scan_partitions(firmware, partitions, cfg)
}

/// Scan `firmware` across an explicit slice of [`FlashPartition`]s.
pub fn scan_partitions(
    firmware: &[u8],
    partitions: &[FlashPartition],
    cfg: ScanConfig,
) -> Result<Vec<DiscoveredCave>, String> {
    let mut caves = Vec::new();

    for part in partitions {
        let usable_end = part.usable_end_addr();
        if usable_end <= part.start_addr {
            continue;
        }
        let Ok(part_off_start) = simos18_addr_to_file_offset(part.start_addr) else {
            continue;
        };
        let Ok(part_off_end) = simos18_addr_to_file_offset(usable_end - 1).map(|o| o + 1) else {
            continue;
        };
        if (part_off_start as usize) >= firmware.len() {
            continue;
        }
        let clamped_off_end = (part_off_end as usize).min(firmware.len());
        let slice = &firmware[part_off_start as usize..clamped_off_end];

        let head_guard = match part.kind {
            CaveKind::Code => cfg.code_head_guard,
            CaveKind::Cal => cfg.cal_head_guard,
        };

        let mut i = 0usize;
        while i < slice.len() {
            let b = slice[i];
            if b == 0x00 || b == 0xFF {
                let run_start = i;
                i += 1;
                while i < slice.len() && slice[i] == b {
                    i += 1;
                }
                let run_end = i;

                let raw_start_addr = part.start_addr + run_start as u32;
                let raw_end_addr = part.start_addr + run_end as u32;
                let is_trailing = raw_end_addr + 0x100 >= usable_end;

                // Apply head guard if preceded by non-blank bytes in this partition
                let guarded_start = if run_start == 0 {
                    align_up(raw_start_addr, cfg.cave_align)
                } else {
                    align_up(raw_start_addr.saturating_add(head_guard), cfg.cave_align)
                };

                // Apply mid-partition tail guard only if followed by non-blank bytes before trailer
                let guarded_end = if run_end == slice.len() {
                    raw_end_addr
                } else {
                    align_down(
                        raw_end_addr.saturating_sub(cfg.mid_partition_tail_guard),
                        16,
                    )
                };

                if guarded_end > guarded_start {
                    let size = guarded_end - guarded_start;
                    if size >= cfg.min_size
                        && let Ok(file_offset) = simos18_addr_to_file_offset(guarded_start)
                    {
                        caves.push(DiscoveredCave {
                            partition: part.name,
                            kind: part.kind,
                            priority: part.priority,
                            address: guarded_start,
                            file_offset,
                            size,
                            fill_byte: b,
                            is_trailing,
                        });
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    // Order by: (kind, partition priority asc, trailing caves first, size desc, address asc)
    caves.sort_by(|a, b| {
        (a.kind as u8)
            .cmp(&(b.kind as u8))
            .then_with(|| a.priority.cmp(&b.priority))
            .then_with(|| b.is_trailing.cmp(&a.is_trailing))
            .then_with(|| b.size.cmp(&a.size))
            .then_with(|| a.address.cmp(&b.address))
    });

    Ok(caves)
}

/// Sequential multi-patch free-space allocator backed by discovered flash caves.
#[derive(Debug, Clone)]
pub struct CaveAllocator {
    free: Vec<DiscoveredCave>,
}

impl CaveAllocator {
    pub fn from_firmware(firmware: &[u8], sw_id: &str, cfg: ScanConfig) -> Result<Self, String> {
        let free = scan_caves(firmware, sw_id, cfg)?;
        Ok(Self { free })
    }

    pub fn caves(&self) -> &[DiscoveredCave] {
        &self.free
    }

    /// Reserve `[res_start, res_start + res_len)` so subsequent allocations avoid it.
    pub fn reserve_range(&mut self, res_start: u32, res_len: u32) {
        if res_len == 0 {
            return;
        }
        let res_end = res_start.saturating_add(res_len);
        let mut updated = Vec::with_capacity(self.free.len() + 1);

        for cave in self.free.drain(..) {
            let c_start = cave.address;
            let c_end = cave.end_address();
            if res_end <= c_start || res_start >= c_end {
                updated.push(cave);
                continue;
            }
            // Left remainder
            if res_start > c_start {
                let left_end = res_start;
                let left_size = left_end - c_start;
                if left_size >= 16 {
                    let mut left = cave.clone();
                    left.size = left_size;
                    updated.push(left);
                }
            }
            // Right remainder (align start up to 16 bytes for clean instruction/data boundary)
            if res_end < c_end {
                let right_start = align_up(res_end, 16);
                if right_start < c_end {
                    let right_size = c_end - right_start;
                    if right_size >= 16
                        && let Ok(off) = simos18_addr_to_file_offset(right_start)
                    {
                        let mut right = cave;
                        right.address = right_start;
                        right.file_offset = off;
                        right.size = right_size;
                        updated.push(right);
                    }
                }
            }
        }
        self.free = updated;
    }

    /// Reserve all fixed hunks already claimed by an existing `.stp` patch.
    pub fn reserve_patch(&mut self, patch: &StpPatch) {
        for h in &patch.hunks {
            self.reserve_range(h.address, h.patch_bytes.len() as u32);
        }
    }

    /// Pick the best available cave of `kind` with at least `min_size` bytes (used for
    /// build-time linker `MEMORY` generation).
    pub fn best_cave(
        &self,
        kind: CaveKind,
        min_size: u32,
        rel24_hook_pcs: &[u32],
    ) -> Option<&DiscoveredCave> {
        self.free.iter().find(|c| {
            c.kind == kind
                && c.size >= min_size
                && (kind != CaveKind::Code
                    || rel24_hook_pcs
                        .iter()
                        .all(|&pc| tricore_rel24_reachable(pc, c.address, c.end_address())))
        })
    }

    /// Allocate `size` bytes (aligned to `align`, minimum 16-byte step between patches)
    /// from the highest-priority eligible cave, updating the allocator in-place.
    pub fn allocate(
        &mut self,
        kind: CaveKind,
        size: u32,
        align: u32,
        rel24_hook_pcs: &[u32],
    ) -> Result<(u32, &'static str), String> {
        if size == 0 {
            return Err(format!("cannot allocate 0 bytes from {}", kind.label()));
        }
        let eff_align = align.max(4);
        for cave in &self.free {
            if cave.kind != kind {
                continue;
            }
            let aligned_start = align_up(cave.address, eff_align);
            let Some(alloc_end) = aligned_start.checked_add(size) else {
                continue;
            };
            if alloc_end > cave.end_address() {
                continue;
            }
            if kind == CaveKind::Code
                && !rel24_hook_pcs
                    .iter()
                    .all(|&pc| tricore_rel24_reachable(pc, aligned_start, alloc_end))
            {
                continue;
            }
            let partition = cave.partition;
            let padded_len = align_up(size, 16);
            self.reserve_range(aligned_start, padded_len);
            return Ok((aligned_start, partition));
        }

        Err(format!(
            "no safe {} free block large enough for {} bytes (0x{size:x}B)",
            kind.label(),
            size
        ))
    }
}

/// Format a GNU `ld` `MEMORY { ... }` fragment defining `CODE_CAVE`, `CAL_CAVE`, and `PATCH_RAM`.
pub fn format_memory_ld(
    sw_id: &str,
    code_origin: u32,
    code_length: u32,
    cal_origin: u32,
    cal_length: u32,
    patch_ram_origin: u32,
    patch_ram_length: u32,
) -> String {
    use std::fmt::Write as _;

    let mut out = String::new();
    let _ = writeln!(
        out,
        "/* Auto-generated by `stp find-cave` for {sw_id} — DO NOT EDIT BY HAND */"
    );
    let _ = writeln!(out, "MEMORY");
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "    CODE_CAVE (rx)  : ORIGIN = 0x{code_origin:08X}, LENGTH = 0x{code_length:08X}"
    );
    let _ = writeln!(
        out,
        "    CAL_CAVE  (r)   : ORIGIN = 0x{cal_origin:08X}, LENGTH = 0x{cal_length:08X}"
    );
    let _ = writeln!(
        out,
        "    PATCH_RAM (rw)  : ORIGIN = 0x{patch_ram_origin:08X}, LENGTH = 0x{patch_ram_length:08X}"
    );
    let _ = writeln!(out, "}}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_synthetic_s50() -> Vec<u8> {
        // Start with non-zero bytes everywhere, then carve realistic blank regions
        let mut bin = vec![0xAAu8; 0x40_0000];
        // TRAP 1: SBOOT 0x000000..0x01C000 all 0x00 (112 KiB)
        bin[0x00_0000..0x01_C000].fill(0x00);
        // TRAP 2: CBOOT blank gap 0x036D52..0x03FBE0 (35.6 KiB)
        bin[0x03_6D52..0x03_FBE0].fill(0x00);
        // ASW1 small internal gap (512 B -> must be rejected by min_size)
        bin[0x06_0000..0x06_0200].fill(0x00);
        // ASW1 real trailing cave: 0x131012..0x13FA00
        bin[0x13_1012..0x13_FA00].fill(0x00);
        // CAL real trailing cave: 0x27CB0E..0x27FA00
        bin[0x27_CB0E..0x27_FA00].fill(0x00);
        // TRAP 3: Unmapped PFLASH1 0x2FFB04..0x400000 (1,025 KiB)
        bin[0x2F_FB04..0x40_0000].fill(0x00);
        bin
    }

    #[test]
    fn scanner_ignores_sboot_cboot_unmapped_and_matches_s50_caves() {
        let bin = make_synthetic_s50();
        let alloc = CaveAllocator::from_firmware(&bin, "SC800S50", ScanConfig::default()).unwrap();

        // Must never select SBOOT (0x80000000), CBOOT (0x8001C000..), or unmapped (0x80900000..)
        for c in alloc.caves() {
            assert!(
                !(0x8000_0000..0x8004_0000).contains(&c.address),
                "selected forbidden boot region: {c:?}"
            );
            assert!(
                c.address < 0x8090_0000,
                "selected unmapped PFLASH1 region: {c:?}"
            );
        }

        let best_code = alloc.best_cave(CaveKind::Code, 64, &[0x8019_4B80]).unwrap();
        assert_eq!(best_code.partition, "ASW1");
        assert_eq!(best_code.address, 0x8013_1100);
        assert_eq!(best_code.size, 0x0000_E900);

        let best_cal = alloc.best_cave(CaveKind::Cal, 64, &[]).unwrap();
        assert_eq!(best_cal.partition, "CAL");
        // 0x8087CB0E + 0x100 head guard = 0x8087CC0E -> aligned to 0x100 = 0x8087CD00
        assert_eq!(best_cal.address, 0x8087_CD00);
        assert_eq!(best_cal.size, 0x0000_2D00);
    }

    #[test]
    fn allocator_stacks_multiple_patches_without_overlap() {
        let bin = make_synthetic_s50();
        let mut alloc =
            CaveAllocator::from_firmware(&bin, "SC800S50", ScanConfig::default()).unwrap();

        let (a_code, _) = alloc
            .allocate(CaveKind::Code, 36, 4, &[0x8019_4B80])
            .unwrap();
        let (b_code, _) = alloc
            .allocate(CaveKind::Code, 640, 16, &[0x8009_60D0])
            .unwrap();
        let (c_code, _) = alloc.allocate(CaveKind::Code, 100, 4, &[]).unwrap();

        assert_eq!(a_code, 0x8013_1100);
        assert_eq!(b_code, 0x8013_1130); // 36B padded up to 48B (0x30)
        assert_eq!(c_code, 0x8013_13B0); // + 0x280 (640B)
    }

    #[test]
    fn simos18_10_forbids_cboot_at_pflash1_base() {
        let mut bin = vec![0x55u8; 0x40_0000];
        // Simos 18.10 has CBOOT at 0x80800000..0x80820000 (file 0x200000..0x220000)
        bin[0x20_0000..0x22_0000].fill(0x00);
        // Valid Simos 18.10 ASW1 trailing cave (0x800F0000..0x800FFA00)
        bin[0x0F_0000..0x0F_FA00].fill(0xFF);
        // Valid Simos 18.10 CAL trailing cave (0x808B8000..0x808BFA00)
        bin[0x2B_8000..0x2B_FA00].fill(0xFF);

        let alloc = CaveAllocator::from_firmware(&bin, "SCGA050", ScanConfig::default()).unwrap();
        for c in alloc.caves() {
            assert!(
                !(0x8080_0000..0x8082_0000).contains(&c.address),
                "selected Simos 18.10 CBOOT: {c:?}"
            );
        }
        assert_eq!(
            alloc.best_cave(CaveKind::Code, 64, &[]).unwrap().address,
            0x800F_0100
        );
        assert_eq!(
            alloc.best_cave(CaveKind::Cal, 64, &[]).unwrap().address,
            0x808B_8100
        );
    }

    #[test]
    fn scans_real_stock_s50_firmware_if_present() {
        let p = std::path::Path::new("../../firmware/stock/5G0906259L__0002.bin");
        if !p.is_file() {
            return;
        }
        let stock = std::fs::read(p).unwrap();
        let alloc =
            CaveAllocator::from_firmware(&stock, "SC800S50", ScanConfig::default()).unwrap();
        let code = alloc.best_cave(CaveKind::Code, 64, &[0x8019_4B80]).unwrap();
        assert_eq!(code.partition, "ASW1");
        assert_eq!(code.address, 0x8013_1100);
        assert_eq!(code.size, 0x0000_E900);

        let cal = alloc.best_cave(CaveKind::Cal, 64, &[]).unwrap();
        assert_eq!(cal.partition, "CAL");
        assert_eq!(cal.address, 0x8087_CD00);
        assert_eq!(cal.size, 0x0000_2D00);
    }

    #[test]
    fn validate_patch_ram_blocks_simostools_vw_flash_hsl_window() {
        // Uncached LMU HSL window (0xB001_E700..0xB001_FF00)
        for (addr, size) in [
            (0xB001_E700, 0x100),  // exact start
            (0xB001_E800, 0x100),  // interior
            (0xB001_E680, 0x100),  // straddles start
            (0xB001_FE80, 0x100),  // straddles end
            (0xB001_E600, 0x2000), // encloses entire window
        ] {
            let err = validate_patch_ram(addr, size).unwrap_err();
            assert!(
                err.contains("SIMOSTOOLS_VW_FLASH_HSL"),
                "unexpected error for 0x{addr:08X}+0x{size:X}: {err}"
            );
        }

        // Cached TC1791 LMU mirror (0x9001_E700..0x9001_FF00)
        let err = validate_patch_ram(0x9001_E700, 0x100).unwrap_err();
        assert!(
            err.contains("SIMOSTOOLS_VW_FLASH_HSL_CACHED"),
            "unexpected error: {err}"
        );

        // Adjacent non-overlapping ranges and existing patch RAM windows pass
        assert!(validate_patch_ram(0xB001_E600, 0x100).is_ok());
        assert!(validate_patch_ram(0xB001_FF00, 0x100).is_ok());
        assert!(validate_patch_ram(DEFAULT_PATCH_RAM_ORIGIN, DEFAULT_PATCH_RAM_LENGTH).is_ok());
        assert!(validate_patch_ram(0xD000_F900, 0x0300).is_ok());

        // Zero size is always allowed; u32 overflow is rejected
        assert!(validate_patch_ram(0xB001_E700, 0).is_ok());
        assert!(validate_patch_ram(0xFFFF_FF00, 0x200).is_err());
    }

    #[test]
    fn format_memory_ld_emits_expected_linker_fragment() {
        let got = format_memory_ld(
            "SC800S50",
            0x8013_1100,
            0x0000_E900,
            0x8087_CD00,
            0x0000_2D00,
            0xD003_F000,
            0x0000_1000,
        );
        let expected = concat!(
            "/* Auto-generated by `stp find-cave` for SC800S50 — DO NOT EDIT BY HAND */\n",
            "MEMORY\n",
            "{\n",
            "    CODE_CAVE (rx)  : ORIGIN = 0x80131100, LENGTH = 0x0000E900\n",
            "    CAL_CAVE  (r)   : ORIGIN = 0x8087CD00, LENGTH = 0x00002D00\n",
            "    PATCH_RAM (rw)  : ORIGIN = 0xD003F000, LENGTH = 0x00001000\n",
            "}\n",
        );
        assert_eq!(got, expected);
    }
}
