//! Target definitions for Simos 18.1 `5G0906259L__0002` (`SC800S50` / `SC8S5031`).
//!
//! Populate `ram` and `hooks` as functions and variables are verified in Ghidra
//! (`ghidra/scoom-patch.gpr`).

use crate::signals::{AxisLookupAsw, EngineSignals, RoRamVar, TurbineSignals};

/// Zero-sized target marker type for Simos 18.1 `SC800S50` (`5G0906259L__0002`).
pub struct S50;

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

/// Verified calibration tables in PFLASH1 (`5G0906259L__0002.bin` / `SC8S5031_C_OEM.a2l`).
pub mod cal {
    /// 16-point X-axis for `ip_fac_bpa_sp` (`ldp_fac_1_ip_fac_bpa_sp`, uncached `0xA081_96FA`).
    pub const LDP_FAC_1_IP_FAC_BPA_SP_ADDR: usize = 0x8081_96FA;
    /// 10-point Y-axis for `ip_fac_bpa_sp` (`ldp_fac_2_ip_fac_bpa_sp`, uncached `0xA081_9748`).
    pub const LDP_FAC_2_IP_FAC_BPA_SP_ADDR: usize = 0x8081_9748;
    /// 16x10 boost pressure actuator precontrol map 0 (`ip_fac_bpa_sp[0]`, uncached `0xA081_99F6`).
    pub const IP_FAC_BPA_SP_0_ADDR: usize = 0x8081_99F6;
    /// 16x10 boost pressure actuator precontrol map 1 (`ip_fac_bpa_sp[1]`, uncached `0xA081_9B36`).
    pub const IP_FAC_BPA_SP_1_ADDR: usize = 0x8081_9B36;
}

/// Verified RAM variables in DSPR/LMU (`SC800S50` matches `SC8S5031_C_OEM.a2l` 1:1).
/// Do NOT write to unverified RAM on a live ECU.
pub mod ram {
    /// ASW Small Data Area base pointer (`a0`).
    pub const SDA_A0_BASE: usize = 0xD001_8000;
    /// `lv_state_vvl_tcha` (`u8`, bit 0) — Valve lift state for turbocharger model.
    pub const LV_STATE_VVL_TCHA_ADDR: usize = 0xD000_0B93;
    /// `fac_1_put_ad` (`u16`) — First parameter for turbine precontrol and adaptation.
    pub const FAC_1_PUT_AD_ADDR: usize = 0xD001_1E04;
    /// `fac_2_put_ad` (`u16`) — Second parameter for turbine precontrol and adaptation.
    pub const FAC_2_PUT_AD_ADDR: usize = 0xD001_1E08;
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xD001_1EEE;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xD001_2400;
    /// `amp` (`u16`) — Ambient pressure (measured or adapted).
    pub const AMP_ADDR: usize = 0xD001_3C76;
}

/// Verified stock ASW helper functions in PFLASH0.
pub mod fns {
    /// 1D axis search / interpolation distribution helper (`FUN_80085526`).
    /// TriCore EABI: `(a4 = axis_ptr: *const u16, a5 = distrib_out: *mut u8, d4 = x_u16_zext: u32)`.
    pub const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0x8008_5526;
    /// 2D map bilinear interpolation helper (`FUN_80085B20`).
    /// TriCore EABI: `(a4 = map_ptr: *const u16, a5 = x_dist: *const u8, a6 = y_dist: *const u8) -> u16`.
    pub const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = 0x8008_5B20;
}

/// Verified stock ASW function hook sites in PFLASH0.
pub mod hooks {
    /// `call 0x80085526` for `ldp_fac_1_ip_fac_bpa_sp` in `CHRG_Turbocharger_turbine_control`.
    pub const SWG_AXIS1_CALLSITE: usize = 0x8019_4B80;
    /// `call 0x80085526` for `ldp_fac_2_ip_fac_bpa_sp` in `CHRG_Turbocharger_turbine_control`.
    pub const SWG_AXIS2_CALLSITE: usize = 0x8019_4B94;
}

impl EngineSignals for S50 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
    const AMP: RoRamVar<u16> = RoRamVar::new(ram::AMP_ADDR);
}

impl TurbineSignals for S50 {
    const FAC_1_PUT_AD: RoRamVar<u16> = RoRamVar::new(ram::FAC_1_PUT_AD_ADDR);
    const FAC_2_PUT_AD: RoRamVar<u16> = RoRamVar::new(ram::FAC_2_PUT_AD_ADDR);
}

impl AxisLookupAsw for S50 {
    const SRV_AXIS_LOOKUP_U16_ADDR: usize = fns::SRV_AXIS_LOOKUP_U16_ADDR;
}
