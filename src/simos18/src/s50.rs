//! Stock symbol and RAM/CAL address definitions for `5G0906259L__0002` (`SC800S50`).
//!
//! Populate this module as functions and RAM variables are identified in Ghidra
//! (`ghidra/scoom-patch.gpr`). Keeping box-code-specific addresses isolated here
//! makes it straightforward to port patches to other Simos 18 box codes later.

/// Software ID string stored in `.stp` headers for `5G0906259L__0002`.
pub const SW_ID: &str = "SC800S50";

/// Placeholder RAM scratch area in unused DSPR/LMU once verified in Ghidra.
/// Do NOT write to unverified RAM addresses on a live ECU — always confirm via
/// Ghidra xrefs that the range is unreferenced by stock ASW.
pub mod ram {
    // Example:
    // pub const ENGINE_RPM_ADDR: usize = 0xD000_xxxx;
}

/// Placeholder stock ASW function hook sites in PFLASH0 once verified in Ghidra.
pub mod hooks {
    // Example:
    // pub const MAIN_10MS_TASK_CALLSITE: usize = 0x8005_xxxx;
}
