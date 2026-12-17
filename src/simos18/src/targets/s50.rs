//! Target definitions for Simos 18.1 `5G0906259L__0002` (`SC800S50` / `SC8S5031`).
//!
//! Only verified RAM variables and ASW helper addresses actively consumed by patch
//! crates belong here; flash caves and hook sites live in `tricore/simos18_s50.ld`
//! and per-patch `patch.s50.json` manifests.

use crate::signals::{
    AxisLookupAsw, EngineSignals, FlexFuelAsw, FlexFuelSignals, Map2dLookupAsw, MultiMapAsw,
    MultiMapSignals, RoRamVar, RwRamVar,
};

/// Zero-sized target marker type for Simos 18.1 `SC800S50` (`5G0906259L__0002`).
pub struct S50;

/// Verified RAM variables in DSPR (`SC800S50` matches `SC8S5031_C_OEM.a2l` 1:1).
/// Do NOT write to unverified RAM on a live ECU.
pub mod ram {
    /// `fac_afu_ratio` (`u8`) — Alternative fuel (ethanol) content ratio (`0..=128` -> `0%..=100%`).
    pub const ETHANOL_RATIO_ADDR: usize = 0xD000_C1C5;
    /// `lv_can_crus_down` (`u8`) — Cruise control `DOWN` / `-` switch.
    pub const CRUISE_DOWN_ADDR: usize = 0xD000_EEDD;
    /// `lv_can_crus_main` (`u8`) — Cruise control main switch on.
    pub const CRUISE_MAIN_ADDR: usize = 0xD000_EEDE;
    /// `lv_can_crus_off` (`u8`) — Cruise control `OFF` / `CANCEL` switch.
    pub const CRUISE_OFF_ADDR: usize = 0xD000_EEDF;
    /// `lv_can_crus_resu` (`u8`) — Cruise control `RESUME` switch.
    pub const CRUISE_RESU_ADDR: usize = 0xD000_EEE0;
    /// `lv_can_crus_set` (`u8`) — Cruise control `SET` switch.
    pub const CRUISE_SET_ADDR: usize = 0xD000_EEE1;
    /// `lv_can_crus_up` (`u8`) — Cruise control `UP` / `+` switch.
    pub const CRUISE_UP_ADDR: usize = 0xD000_EEE2;
    /// `gear` (`u8`) — Actual engaged gear (`0..=15`).
    pub const ACTUAL_GEAR_ADDR: usize = 0xD000_F39A;
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xD001_1EEE;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xD001_2400;
    /// `maf_fg_cyl_ign[0][2]` (`u16`) — Fresh gas mass flow per stroke used for ignition maps.
    pub const IGN_LOAD_MAF_ADDR: usize = 0xD001_3E5A;
    /// `NDispOptm_n_VW` (`u16`) — Dashboard tachometer engine speed (`0.25 RPM/LSB`).
    pub const TACH_DISPLAY_N_ADDR: usize = 0xD001_B308;
    /// `VLCSt_st_VW` (`u8`) — Cruise control state machine (`2` = active regulation).
    pub const VLC_STATE_ADDR: usize = 0xD001_B6CD;
}

/// Verified stock ASW helper functions in PFLASH0.
pub mod fns {
    /// Combined `(u8 X-axis, u16 Y-axis) -> u8` 2D map lookup helper (`0x80084E48`).
    /// TriCore EABI: `(a4 = map_ptr, a5 = x_axis_u8, a6 = y_axis_u16, d4 = x_u8, d5 = y_u16) -> u8 in d2`.
    pub const SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR: usize = 0x8008_4E48;
    /// 1D axis search / interpolation distribution helper (`FUN_80085526`).
    /// TriCore EABI: `(a4 = axis_ptr: *const u16, a5 = distrib_out: *mut u8, d4 = x_u16_zext: u32)`.
    pub const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0x8008_5526;
    /// 2D bilinear `u8` map interpolation helper (`0x80085720`).
    /// TriCore EABI: `(a4 = map_ptr: *const u8, a5 = x_dist: *const u8, a6 = y_dist: *const u8) -> u8 in d2`.
    pub const SRV_MAP_2D_LOOKUP_U8_ADDR: usize = 0x8008_5720;
    /// 2D bilinear `u16` map interpolation helper (`FUN_80085B20`).
    /// TriCore EABI: `(a4 = map_ptr: *const u16, a5 = x_dist: *const u8, a6 = y_dist: *const u8) -> u16 in d2`.
    pub const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = 0x8008_5B20;
    /// Stock NVM block default/reset callback (`0x8005F98C` slot, 104-byte block `0x8005EEF0`).
    pub const STOCK_NVM_RESET_ADDR: usize = 0x800E_3F8C;
    /// Stock NVM block load callback (`0x8005F980` slot; uses bytes `0..=39`, `40..=103` free).
    pub const STOCK_NVM_LOAD_ADDR: usize = 0x800E_3FEC;
    /// Stock NVM block store callback (`0x8005F984` slot; uses bytes `0..=39`, `40..=103` free).
    pub const STOCK_NVM_STORE_ADDR: usize = 0x800E_4090;
    /// Stock dashboard tachometer display update routine (`NDispOptm`, called at `0x808B0EF4`).
    pub const STOCK_TACH_DISPLAY_TASK_ADDR: usize = 0x8014_C858;
    /// Stock 10 ms cruise-control evaluation routine (called at `0x801DE5CA`).
    pub const STOCK_CRUISE_TASK_ADDR: usize = 0x8018_101C;
}

/// Verified stock calibration axis addresses in PFLASH1 (`0xA08xxxxx` uncached CAL mirror).
pub mod cal_axes {
    /// `ldpm_maf_ip_iga_bas_igsp` — 16-point ignition load (`MAF`) axis.
    pub const IGN_MAF_AXIS_ADDR: usize = 0xA083_CDBA;
    /// `ldpm_n_ip_iga_bas_igsp` — 16-point ignition engine speed (`N`) axis.
    pub const IGN_N_AXIS_ADDR: usize = 0xA083_CE58;
}

impl EngineSignals for S50 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
}

impl MultiMapSignals for S50 {
    const ACTUAL_GEAR: RoRamVar<u8> = RoRamVar::new(ram::ACTUAL_GEAR_ADDR);
    const CRUISE_DOWN: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_DOWN_ADDR);
    const CRUISE_MAIN: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_MAIN_ADDR);
    const CRUISE_OFF: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_OFF_ADDR);
    const CRUISE_RESU: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_RESU_ADDR);
    const CRUISE_SET: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_SET_ADDR);
    const CRUISE_UP: RoRamVar<u8> = RoRamVar::new(ram::CRUISE_UP_ADDR);
    const VLC_STATE: RoRamVar<u8> = RoRamVar::new(ram::VLC_STATE_ADDR);
    const TACH_DISPLAY_N: RwRamVar<u16> = RwRamVar::new(ram::TACH_DISPLAY_N_ADDR);
}

impl AxisLookupAsw for S50 {
    const SRV_AXIS_LOOKUP_U16_ADDR: usize = fns::SRV_AXIS_LOOKUP_U16_ADDR;
}

impl Map2dLookupAsw for S50 {
    const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = fns::SRV_MAP_2D_LOOKUP_U16_ADDR;
}

impl MultiMapAsw for S50 {
    const STOCK_CRUISE_TASK_ADDR: usize = fns::STOCK_CRUISE_TASK_ADDR;
    const STOCK_TACH_DISPLAY_TASK_ADDR: usize = fns::STOCK_TACH_DISPLAY_TASK_ADDR;
    const STOCK_NVM_LOAD_ADDR: usize = fns::STOCK_NVM_LOAD_ADDR;
    const STOCK_NVM_STORE_ADDR: usize = fns::STOCK_NVM_STORE_ADDR;
    const STOCK_NVM_RESET_ADDR: usize = fns::STOCK_NVM_RESET_ADDR;
}

impl FlexFuelSignals for S50 {
    const ETHANOL_RATIO: RoRamVar<u8> = RoRamVar::new(ram::ETHANOL_RATIO_ADDR);
    const IGN_LOAD_MAF: RoRamVar<u16> = RoRamVar::new(ram::IGN_LOAD_MAF_ADDR);
}

impl FlexFuelAsw for S50 {
    const SRV_MAP_2D_LOOKUP_U8_ADDR: usize = fns::SRV_MAP_2D_LOOKUP_U8_ADDR;
    const SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR: usize = fns::SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR;
    const IGN_N_AXIS_ADDR: usize = cal_axes::IGN_N_AXIS_ADDR;
    const IGN_MAF_AXIS_ADDR: usize = cal_axes::IGN_MAF_AXIS_ADDR;
}
