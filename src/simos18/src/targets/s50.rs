//! Target definitions for Simos 18.1 `5G0906259L__0002` (`SC800S50` / `SC8S5031`).
//!
//! Only verified RAM variables and ASW helper addresses actively consumed by patch
//! crates belong here; flash caves and hook sites live in `tricore/simos18_s50.ld`
//! and per-patch `patch.s50.json` manifests.

use crate::signals::{AxisLookupAsw, EngineSignals, RoRamVar};

/// Zero-sized target marker type for Simos 18.1 `SC800S50` (`5G0906259L__0002`).
pub struct S50;

/// Verified RAM variables in DSPR (`SC800S50` matches `SC8S5031_C_OEM.a2l` 1:1).
/// Do NOT write to unverified RAM on a live ECU.
pub mod ram {
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xD001_1EEE;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xD001_2400;
}

/// Verified stock ASW helper functions in PFLASH0.
pub mod fns {
    /// 1D axis search / interpolation distribution helper (`FUN_80085526`).
    /// TriCore EABI: `(a4 = axis_ptr: *const u16, a5 = distrib_out: *mut u8, d4 = x_u16_zext: u32)`.
    pub const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0x8008_5526;
}

impl EngineSignals for S50 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
}

impl AxisLookupAsw for S50 {
    const SRV_AXIS_LOOKUP_U16_ADDR: usize = fns::SRV_AXIS_LOOKUP_U16_ADDR;
}
