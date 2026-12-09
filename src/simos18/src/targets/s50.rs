//! Target definitions for Simos 18.1 `5G0906259L__0002` (`SC800S50` / `SC8S5031`).
//!
//! Populate `ram` and `hooks` as functions and variables are verified in Ghidra
//! (`ghidra/scoom-patch.gpr`).

/// Software ID string stored in `.stp` headers.
pub const SW_ID: &str = "SC800S50";
/// OEM A2L EPK identifier (`SC8S5031_C_OEM.a2l`).
pub const EPK: &str = "SC8S500";
/// EPK address in uncached PFLASH1 (`0xA0800008` / cached `0x80800008`).
pub const EPK_ADDR: usize = 0xA080_0008;

/// Flash partition layout from `SC8S5031_C_OEM.a2l` (Simos 18.1).
pub mod partitions {
    pub const SBOOT_ADDR: usize = 0x8000_0000;
    pub const SBOOT_SIZE: usize = 0x0001_4000;

    pub const CBOOT_ADDR: usize = 0x8001_C000;
    pub const CBOOT_SIZE: usize = 0x0002_4000;

    pub const ASW1_ADDR: usize = 0x8004_0000;
    pub const ASW1_SIZE: usize = 0x0010_0000;

    pub const ASW2_ADDR: usize = 0x8014_0000;
    pub const ASW2_SIZE: usize = 0x000C_0000;

    pub const CAL_ADDR: usize = 0x8080_0000;
    pub const CAL_SIZE: usize = 0x0008_0000;
}

/// Verified zero-filled flash caves in stock `5G0906259L__0002.bin`.
pub mod caves {
    /// Primary ASW code cave in PFLASH0 (`0x80131100..0x8013FA00`, ~58 KiB).
    pub const CODE_CAVE_PRIMARY_ADDR: usize = 0x8013_1100;
    pub const CODE_CAVE_PRIMARY_SIZE: usize = 0x0000_E900;

    /// Secondary ASW code cave in PFLASH0 (`0x80036E00..0x8003FBE0`, ~35 KiB).
    pub const CODE_CAVE_SECONDARY_ADDR: usize = 0x8003_6E00;
    pub const CODE_CAVE_SECONDARY_SIZE: usize = 0x0000_8DE0;

    /// Tail code cave in PFLASH0 (`0x801FE3A4..0x801FFA00`, ~5.5 KiB).
    pub const CODE_CAVE_TAIL_ADDR: usize = 0x801F_E3A4;
    pub const CODE_CAVE_TAIL_SIZE: usize = 0x0000_165C;

    /// Primary calibration / rodata cave in PFLASH1 (`0x8087CB10..0x8087FA00`, ~11.7 KiB).
    pub const CAL_CAVE_PRIMARY_ADDR: usize = 0x8087_CB10;
    pub const CAL_CAVE_PRIMARY_SIZE: usize = 0x0000_2EF0;
}

/// Verified RAM variables in DSPR/LMU. Do NOT write to unverified RAM on a live ECU.
pub mod ram {
    // Example:
    // pub const ENGINE_RPM_ADDR: usize = 0xD000_xxxx;
}

/// Verified stock ASW function hook sites in PFLASH0.
pub mod hooks {
    // Example:
    // pub const MAIN_10MS_TASK_CALLSITE: usize = 0x8005_xxxx;
}
