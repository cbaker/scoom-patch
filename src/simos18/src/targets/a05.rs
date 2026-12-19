//! Target definitions for Simos 18.10 `8V0906259Q__0002` (`SCGA050` / `SCGA0531`).
//!
//! Only verified RAM variables, CAL axes, and ASW helper addresses actively consumed by patch
//! crates belong here; flash caves and hook sites live in per-patch `patch.a05.json` manifests.

use crate::signals::{
    AxisLookupAsw, EngineSignals, FlexFuelAsw, FlexFuelSignals, Map2dLookupAsw, MultiMapAsw,
    MultiMapSignals, RoRamVar, RwRamVar,
};

/// Zero-sized target marker type for Simos 18.10 `SCGA050` (`8V0906259Q__0002`).
pub struct A05;

/// Verified RAM variables in `LMU_RAM` (`0xB000xxxx`) & `DSPR` (`0xD001xxxx`) (`SCGA0531_C_OEM.a2l`).
pub mod ram {
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xB000_967A;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xB000_9C7C;
    /// `maf_fg_cyl_ign[0][2]` (`u16`) — Fresh gas mass flow per stroke used for ignition maps.
    pub const IGN_LOAD_MAF_ADDR: usize = 0xB000_BBF4;
    /// `fac_afu_ratio` (`u8`) — Alternative fuel (ethanol) content ratio (`0..=128` -> `0%..=100%`).
    pub const ETHANOL_RATIO_ADDR: usize = 0xD001_2662;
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

/// Verified stock ASW helper functions in `8V0906259Q__0002.bin` (`SCGA050`).
pub mod fns {
    /// Combined `(u8 X-axis, u16 Y-axis) -> u8` 2D map lookup helper (`0x80073508`).
    pub const SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR: usize = 0x8007_3508;
    /// 1D axis search / interpolation distribution helper (`FUN_80073be6`).
    pub const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0x8007_3BE6;
    /// 2D bilinear `u8` map interpolation helper (`0x80073DE0`).
    pub const SRV_MAP_2D_LOOKUP_U8_ADDR: usize = 0x8007_3DE0;
    /// 2D bilinear `u16` map interpolation helper (`FUN_800741e0`).
    pub const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = 0x8007_41E0;
    /// Stock dashboard tachometer display update routine (`NDispOptm`, called at `0x80196BD2`).
    pub const STOCK_TACH_DISPLAY_TASK_ADDR: usize = 0x8012_1B78;
    /// Stock 10 ms cruise-control evaluation routine (called at `0x809343C2`).
    pub const STOCK_CRUISE_TASK_ADDR: usize = 0x808C_4914;
    /// Stock NVM block default/reset callback (`0x80045B90` slot).
    pub const STOCK_NVM_RESET_ADDR: usize = 0x809A_C43C;
    /// Stock NVM block load callback (`0x80045B84` slot; uses bytes `0..=39`, `40..=103` free).
    pub const STOCK_NVM_LOAD_ADDR: usize = 0x809A_C4F8;
    /// Stock NVM block store callback (`0x80045B88` slot; uses bytes `0..=39`, `40..=103` free).
    pub const STOCK_NVM_STORE_ADDR: usize = 0x809A_C5F8;
}

/// Verified stock calibration axis addresses in PFLASH1 (`0xA08xxxxx` uncached CAL mirror).
pub mod cal_axes {
    /// `ldpm_maf_ip_iga_bas_igsp` — 16-point ignition load (`MAF`) axis.
    pub const IGN_MAF_AXIS_ADDR: usize = 0xA086_7A3C;
    /// `ldpm_n_ip_iga_bas_igsp` — 18-point ignition engine speed (`N`) axis.
    pub const IGN_N_AXIS_ADDR: usize = 0xA086_7ADC;
}

impl EngineSignals for A05 {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(ram::ENGINE_SPEED_N_ADDR);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(ram::PUT_SP_ADDR);
}

impl MultiMapSignals for A05 {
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

impl AxisLookupAsw for A05 {
    const SRV_AXIS_LOOKUP_U16_ADDR: usize = fns::SRV_AXIS_LOOKUP_U16_ADDR;
}

impl Map2dLookupAsw for A05 {
    const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = fns::SRV_MAP_2D_LOOKUP_U16_ADDR;
}

impl MultiMapAsw for A05 {
    const STOCK_CRUISE_TASK_ADDR: usize = fns::STOCK_CRUISE_TASK_ADDR;
    const STOCK_TACH_DISPLAY_TASK_ADDR: usize = fns::STOCK_TACH_DISPLAY_TASK_ADDR;
    const STOCK_NVM_LOAD_ADDR: usize = fns::STOCK_NVM_LOAD_ADDR;
    const STOCK_NVM_STORE_ADDR: usize = fns::STOCK_NVM_STORE_ADDR;
    const STOCK_NVM_RESET_ADDR: usize = fns::STOCK_NVM_RESET_ADDR;
}

impl FlexFuelSignals for A05 {
    const ETHANOL_RATIO: RoRamVar<u8> = RoRamVar::new(ram::ETHANOL_RATIO_ADDR);
    const IGN_LOAD_MAF: RoRamVar<u16> = RoRamVar::new(ram::IGN_LOAD_MAF_ADDR);
}

impl FlexFuelAsw for A05 {
    const SRV_MAP_2D_LOOKUP_U8_ADDR: usize = fns::SRV_MAP_2D_LOOKUP_U8_ADDR;
    const SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR: usize = fns::SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR;
    const IGN_N_AXIS_ADDR: usize = cal_axes::IGN_N_AXIS_ADDR;
    const IGN_MAF_AXIS_ADDR: usize = cal_axes::IGN_MAF_AXIS_ADDR;
}
