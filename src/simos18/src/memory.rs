//! Infineon TriCore TC1791 (Continental Simos 18 / 18.10) hardware memory map.
//!
//! Mirrors the Ghidra memory map in `ghidra/scripts/SetupSimos18MemoryMap.java`.
//! Box-code-specific RAM variables and ASW helpers live under `crate::targets`.

/// Cached Program Flash Bank 0 (up to 2 MiB) — file offsets `0x000000..0x1FFFFF`.
pub const PFLASH0_BASE: usize = 0x8000_0000;
pub const PFLASH0_SIZE: usize = 0x0020_0000;

/// Cached Program Flash Bank 1 (1–2 MiB depending on variant) — file offsets `0x200000..`.
pub const PFLASH1_BASE: usize = 0x8080_0000;
pub const PFLASH1_SIZE: usize = 0x0020_0000;

/// Uncached mirror of PFLASH0 (Segment 10).
pub const PFLASH0_UNCACHED: usize = 0xA000_0000;
/// Uncached mirror of PFLASH1 (Segment 10).
pub const PFLASH1_UNCACHED: usize = 0xA080_0000;

/// Data Flash / Emulated EEPROM (512 KiB).
pub const DFLASH_BASE: usize = 0xAF00_0000;
pub const DFLASH_SIZE: usize = 0x0008_0000;

/// Local Memory Unit / Overlay SRAM (128 KiB window on TC1791).
pub const LMU_RAM_BASE: usize = 0xB000_0000;
pub const LMU_RAM_SIZE: usize = 0x0002_0000;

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

/// Convert a TC1791 cached (`0x80xxxxxx`) or uncached (`0xA0xxxxxx`) PFLASH address
/// to a flat `.bin` file offset.
#[inline]
pub const fn pflash_to_file_offset(addr: usize) -> Option<usize> {
    if addr >= PFLASH0_BASE && addr < PFLASH0_BASE + PFLASH0_SIZE {
        Some(addr - PFLASH0_BASE)
    } else if addr >= PFLASH0_UNCACHED && addr < PFLASH0_UNCACHED + PFLASH0_SIZE {
        Some(addr - PFLASH0_UNCACHED)
    } else if addr >= PFLASH1_BASE && addr < PFLASH1_BASE + PFLASH1_SIZE {
        Some(PFLASH0_SIZE + (addr - PFLASH1_BASE))
    } else if addr >= PFLASH1_UNCACHED && addr < PFLASH1_UNCACHED + PFLASH1_SIZE {
        Some(PFLASH0_SIZE + (addr - PFLASH1_UNCACHED))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_cached_and_uncached_pflash() {
        assert_eq!(pflash_to_file_offset(0x8000_0000), Some(0x00_0000));
        assert_eq!(pflash_to_file_offset(0xA000_1234), Some(0x00_1234));
        assert_eq!(pflash_to_file_offset(0x8080_0000), Some(0x20_0000));
        assert_eq!(pflash_to_file_offset(0xA082_0008), Some(0x22_0008));
        assert_eq!(pflash_to_file_offset(0xD000_0000), None);
    }
}
