//! Target definitions for Simos 18.10 (`SCGA050` / `SCGA0531`).
//!
//! Flash partition layout is derived from `reference/SCGA0531_C_OEM.a2l`.
//! Populate `caves`, `ram`, and `hooks` once verified against a stock binary in Ghidra.

/// Software ID string stored in `.stp` headers (update to exact box SW ID if needed).
pub const SW_ID: &str = "SCGA050";
/// OEM A2L EPK identifier (`SCGA0531_C_OEM.a2l`).
pub const EPK: &str = "SCGA050";
/// EPK address in uncached PFLASH1 (`0xA0820008` / cached `0x80820008`).
pub const EPK_ADDR: usize = 0xA082_0008;

/// Flash partition layout from `SCGA0531_C_OEM.a2l` (Simos 18.10).
/// Note that CBOOT moved to `0x80800000` (start of PFLASH1) and CAL starts at `0x80820000`.
pub mod partitions {
    pub const SBOOT0_ADDR: usize = 0x8000_0000;
    pub const SBOOT0_SIZE: usize = 0x0001_4000;

    pub const SBOOT1_ADDR: usize = 0x8001_C000;
    pub const SBOOT1_SIZE: usize = 0x0000_4000;

    pub const ASW0_ADDR: usize = 0x8002_0000;
    pub const ASW0_SIZE: usize = 0x000E_0000;

    pub const ASW1_ADDR: usize = 0x8010_0000;
    pub const ASW1_SIZE: usize = 0x0010_0000;

    pub const CBOOT_ADDR: usize = 0x8080_0000;
    pub const CBOOT_SIZE: usize = 0x0002_0000;

    pub const CAL_ADDR: usize = 0x8082_0000;
    pub const CAL_SIZE: usize = 0x000A_0000;
}

/// Verified zero-filled flash caves (populate after inspecting a stock SCGA05 binary).
pub mod caves {
    // Example:
    // pub const CODE_CAVE_PRIMARY_ADDR: usize = 0x801F_xxxx;
    // pub const CODE_CAVE_PRIMARY_SIZE: usize = 0x0000_xxxx;
}

/// Verified RAM variables in DSPR/LMU. Do NOT write to unverified RAM on a live ECU.
pub mod ram {}

/// Verified stock ASW function hook sites in PFLASH0.
pub mod hooks {}
