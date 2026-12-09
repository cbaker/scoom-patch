//! Infineon TriCore TC1791 (Continental Simos 18) memory map and verified S50 code caves.
//!
//! Mirrors the Ghidra memory map in `ghidra/scripts/SetupSimos18MemoryMap.java`.

/// Cached Program Flash Bank 0 (ASW / code) — file offsets `0x000000..0x1FFFFF`.
pub const PFLASH0_BASE: usize = 0x8000_0000;
pub const PFLASH0_SIZE: usize = 0x0020_0000;

/// Cached Program Flash Bank 1 (CAL / ASW2) — file offsets `0x200000..0x3FFFFF`.
pub const PFLASH1_BASE: usize = 0x8080_0000;
pub const PFLASH1_SIZE: usize = 0x0020_0000;

/// Uncached mirror of PFLASH0 (Segment 10).
pub const PFLASH0_UNCACHED: usize = 0xA000_0000;
/// Uncached mirror of PFLASH1 (Segment 10).
pub const PFLASH1_UNCACHED: usize = 0xA080_0000;

/// Data Flash / Emulated EEPROM (512 KiB).
pub const DFLASH_BASE: usize = 0xAF00_0000;
pub const DFLASH_SIZE: usize = 0x0008_0000;

/// Local Memory Unit SRAM (64 KiB).
pub const LMU_RAM_BASE: usize = 0xB000_0000;
pub const LMU_RAM_SIZE: usize = 0x0001_0000;

/// Program Scratch-Pad RAM (64 KiB).
pub const PSPR_BASE: usize = 0xC000_0000;
pub const PSPR_SIZE: usize = 0x0001_0000;

/// Data Scratch-Pad RAM (256 KiB).
pub const DSPR_BASE: usize = 0xD000_0000;
pub const DSPR_SIZE: usize = 0x0004_0000;

/// Peripheral Special Function Registers (4 MiB).
pub const SFR_LOW_BASE: usize = 0xF000_0000;
pub const SFR_LOW_SIZE: usize = 0x0040_0000;

/// Core / System Special Function Registers (18 MiB).
pub const SFR_HIGH_BASE: usize = 0xF7E0_0000;
pub const SFR_HIGH_SIZE: usize = 0x0120_0000;

/// Verified zero-filled flash caves in stock `5G0906259L__0002.bin` (SC800S50).
pub mod s50_caves {
    /// Primary ASW code cave in PFLASH0 (`0x80131100..0x8013FA00`, ~58 KiB).
    pub const CODE_CAVE_PRIMARY_ADDR: usize = 0x8013_1100;
    pub const CODE_CAVE_PRIMARY_SIZE: usize = 0x0000_E900;

    /// Secondary ASW code cave in PFLASH0 (`0x80036E00..0x8003FBE0`, ~35 KiB).
    pub const CODE_CAVE_SECONDARY_ADDR: usize = 0x8003_6E00;
    pub const CODE_CAVE_SECONDARY_SIZE: usize = 0x0000_8DE0;

    /// Small tail code cave in PFLASH0 (`0x801FE3A4..0x801FFA00`, ~5.5 KiB).
    pub const CODE_CAVE_TAIL_ADDR: usize = 0x801F_E3A4;
    pub const CODE_CAVE_TAIL_SIZE: usize = 0x0000_165C;

    /// Primary calibration / rodata cave in PFLASH1 (`0x8087CB10..0x8087FA00`, ~11.7 KiB).
    pub const CAL_CAVE_PRIMARY_ADDR: usize = 0x8087_CB10;
    pub const CAL_CAVE_PRIMARY_SIZE: usize = 0x0000_2EF0;
}

/// Convert a TC1791 cached PFLASH address (`0x80xxxxxx`) to a flat 4 MiB `.bin` offset.
#[inline]
pub const fn pflash_to_file_offset(addr: usize) -> Option<usize> {
    if addr >= PFLASH0_BASE && addr < PFLASH0_BASE + PFLASH0_SIZE {
        Some(addr - PFLASH0_BASE)
    } else if addr >= PFLASH1_BASE && addr < PFLASH1_BASE + PFLASH1_SIZE {
        Some(PFLASH0_SIZE + (addr - PFLASH1_BASE))
    } else {
        None
    }
}
