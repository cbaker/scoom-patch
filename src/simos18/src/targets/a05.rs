//! Target definitions for Simos 18.10 (`SCGA050` / `SCGA0531`).
//!
//! RAM addresses below are derived from `reference/SCGA0531_C_OEM.a2l`. Always
//! cross-check offsets and implement `AxisLookupAsw` once verified against the
//! exact stock A05 `.bin` in Ghidra; flash caves and hook sites belong in
//! `tricore/simos18_a05.ld` and per-patch `patch.a05.json` manifests.

use crate::signals::{EngineSignals, MultiMapSignals, RoRamVar, RwRamVar};

/// Zero-sized target marker type for Simos 18.10 `SCGA050` (`SCGA0531`).
pub struct A05;

/// OEM A2L RAM variables in `LMU_RAM` & `DSPR` (`SCGA0531_C_OEM.a2l`).
/// Cross-check against your exact stock A05 binary in Ghidra before flashing; do NOT write to unverified RAM.
pub mod ram {
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xB000_967A;
    /// `pv_av_h` (`u16`) — Accelerator pedal position (high resolution).
    pub const PEDAL_PV_AV_H_ADDR: usize = 0xB000_984C;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xB000_9C7C;
    /// `lv_bls` (`u8`) — Brake light switch active.
    pub const BRAKE_SWITCH_BLS_ADDR: usize = 0xD000_065A;
    /// `lv_can_crus_down` (`u8`) — Cruise control `DOWN` / `-` switch.
    pub const CRUISE_DOWN_ADDR: usize = 0xD001_5D9E;
    /// `lv_can_crus_main` (`u8`) — Cruise control main switch on.
    pub const CRUISE_MAIN_ADDR: usize = 0xD001_5D9F;
    /// `lv_can_crus_off` (`u8`) — Cruise control `OFF` / `CANCEL` switch.
    pub const CRUISE_OFF_ADDR: usize = 0xD001_5DA0;
    /// `lv_can_crus_resu` (`u8`) — Cruise control `RESUME` switch.
    pub const CRUISE_RESU_ADDR: usize = 0xD001_5DA1;
    /// `lv_can_crus_set` (`u8`) — Cruise control `SET` switch.
    pub const CRUISE_SET_ADDR: usize = 0xD001_5DA2;
    /// `lv_can_crus_up` (`u8`) — Cruise control `UP` / `+` switch.
    pub const CRUISE_UP_ADDR: usize = 0xD001_5DA3;
    /// `gear` (`u8`) — Actual engaged gear (`0..=15`).
    pub const ACTUAL_GEAR_ADDR: usize = 0xD001_62F7;
    /// `NDispOptm_n_VW` (`u16`) — Dashboard tachometer engine speed (`0.25 RPM/LSB`).
    pub const TACH_DISPLAY_N_ADDR: usize = 0xD001_A0C8;
    /// `VLCSt_st_VW` (`u8`) — Cruise control state machine (`2` = active regulation).
    pub const VLC_STATE_ADDR: usize = 0xD001_A4AB;
}

impl EngineSignals for A05 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
}

impl MultiMapSignals for A05 {
    const ACTUAL_GEAR: RoRamVar<u8> = RoRamVar::new(ram::ACTUAL_GEAR_ADDR);
    const PEDAL_PV_AV_H: RoRamVar<u16> = RoRamVar::new(ram::PEDAL_PV_AV_H_ADDR);
    const BRAKE_SWITCH_BLS: RoRamVar<u8> = RoRamVar::new(ram::BRAKE_SWITCH_BLS_ADDR);
    const CRUISE_DOWN: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_DOWN_ADDR);
    const CRUISE_MAIN: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_MAIN_ADDR);
    const CRUISE_OFF: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_OFF_ADDR);
    const CRUISE_RESU: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_RESU_ADDR);
    const CRUISE_SET: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_SET_ADDR);
    const CRUISE_UP: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_UP_ADDR);
    const VLC_STATE: RoRamVar<u8> = RoRamVar::new(ram::VLC_STATE_ADDR);
    const TACH_DISPLAY_N: RwRamVar<u16> = RwRamVar::new(ram::TACH_DISPLAY_N_ADDR);
}
