//! Target definitions for Simos 18.10 (`SCGA050` / `SCGA0531`).
//!
//! RAM addresses below are derived from `reference/SCGA0531_C_OEM.a2l`. Always
//! cross-check offsets and implement `AxisLookupAsw` once verified against the
//! exact stock A05 `.bin` in Ghidra; flash caves and hook sites belong in
//! `tricore/simos18_a05.ld` and per-patch `patch.a05.json` manifests.

use crate::signals::{EngineSignals, RoRamVar};

/// Zero-sized target marker type for Simos 18.10 `SCGA050` (`SCGA0531`).
pub struct A05;

/// OEM A2L RAM variables in `LMU_RAM` (`SCGA0531_C_OEM.a2l`).
/// Cross-check against your exact stock A05 binary in Ghidra before flashing; do NOT write to unverified RAM.
pub mod ram {
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xB000_967A;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xB000_9C7C;
}

impl EngineSignals for A05 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
}
