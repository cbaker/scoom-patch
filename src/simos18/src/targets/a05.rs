//! Target definitions for Simos 18.10 (`SCGA050` / `SCGA0531`).
//!
//! Flash partition layout, `cal`, and `ram` addresses below are derived from
//! `reference/SCGA0531_C_OEM.a2l`. Always cross-check RAM/CAL offsets and populate
//! `caves`, `fns` (`AxisLookupAsw`), and `hooks` once verified against the exact
//! stock A05 `.bin` in Ghidra.

use crate::signals::{EngineSignals, RoRamVar, TurbineSignals};

/// Zero-sized target marker type for Simos 18.10 `SCGA050` (`SCGA0531`).
pub struct A05;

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

/// Verified zero-filled flash caves (populate after inspecting a stock A05 binary).
pub mod caves {
    // Example:
    // pub const CODE_CAVE_PRIMARY_ADDR: usize = 0x801F_xxxx;
    // pub const CODE_CAVE_PRIMARY_SIZE: usize = 0x0000_xxxx;
}

/// Calibration tables from `SCGA0531_C_OEM.a2l` (PFLASH1 CAL starts at `0x8082_0000`).
pub mod cal {
    /// 16-point X-axis for `ip_fac_bpa_sp` (`ldp_fac_1_ip_fac_bpa_sp`, uncached `0xA083_D090`).
    pub const LDP_FAC_1_IP_FAC_BPA_SP_ADDR: usize = 0x8083_D090;
    /// 10-point Y-axis for `ip_fac_2_ip_fac_bpa_sp` (`ldp_fac_2_ip_fac_bpa_sp`, uncached `0xA083_D0DE`).
    pub const LDP_FAC_2_IP_FAC_BPA_SP_ADDR: usize = 0x8083_D0DE;
    /// 16x10 boost pressure actuator precontrol map 0 (`ip_fac_bpa_sp[0]`, uncached `0xA083_D368`).
    pub const IP_FAC_BPA_SP_0_ADDR: usize = 0x8083_D368;
    /// 16x10 boost pressure actuator precontrol map 1 (`ip_fac_bpa_sp[1]`, uncached `0xA083_D4A8`).
    pub const IP_FAC_BPA_SP_1_ADDR: usize = 0x8083_D4A8;
}

/// OEM A2L RAM variables in `LMU_RAM` (`SCGA0531_C_OEM.a2l`).
/// Cross-check against your exact stock A05 binary in Ghidra before flashing; do NOT write to unverified RAM.
pub mod ram {
    /// `fac_1_put_ad` (`u16`) — First parameter for turbine precontrol and adaptation.
    pub const FAC_1_PUT_AD_ADDR: usize = 0xB000_957C;
    /// `fac_2_put_ad` (`u16`) — Second parameter for turbine precontrol and adaptation.
    pub const FAC_2_PUT_AD_ADDR: usize = 0xB000_9582;
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xB000_967A;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xB000_9C7C;
    /// `amp` (`u16`) — Ambient pressure (measured or adapted).
    pub const AMP_ADDR: usize = 0xB000_B246;
}

/// Verified stock ASW helper functions in PFLASH0.
/// Populate and implement `AxisLookupAsw for A05` once verified in Ghidra against a stock A05 `.bin`.
pub mod fns {}

/// Verified stock ASW function hook sites in PFLASH0.
pub mod hooks {}

impl EngineSignals for A05 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
    const AMP: RoRamVar<u16> = RoRamVar::new(ram::AMP_ADDR);
}

impl TurbineSignals for A05 {
    const FAC_1_PUT_AD: RoRamVar<u16> = RoRamVar::new(ram::FAC_1_PUT_AD_ADDR);
    const FAC_2_PUT_AD: RoRamVar<u16> = RoRamVar::new(ram::FAC_2_PUT_AD_ADDR);
}
