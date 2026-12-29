//! Target definitions for Simos 18.10 `8V0906259Q__0002` (`SCGA050` / `SCGA0531`).
//!
//! Only verified RAM variables, CAL axes, and ASW helper addresses actively consumed by patch
//! crates belong here; flash caves and hook sites live in per-patch `patch.a05.json` manifests.

use crate::signals::{
    AxisLookupAsw, CbootRecovery, EngineSignals, FlexFuelAsw, FlexFuelSignals, Map2dLookupAsw,
    MultiMapAsw, MultiMapSignals, OhpTorqueLimit, PneumaticWastegateBsw, RoRamVar,
    RollingAntilagAsw, RollingAntilagSignals, RwRamVar, UdsBootControl,
};

/// Zero-sized target marker type for Simos 18.10 `SCGA050` (`8V0906259Q__0002`).
pub struct A05;

/// Verified RAM variables in `LMU_RAM` (`0xB000xxxx`) & `DSPR` (`0xD001xxxx`) (`SCGA0531_C_OEM.a2l`).
pub mod ram {
    /// `lv_mt` (`u8`, `LMU_RAM`) — Manual transmission fitted flag (`0` = DSG/AT, `1` = MT).
    pub const IS_MANUAL_TRANS_ADDR: usize = 0xB000_1B68;
    /// Persistent CBOOT/ASW reset-reason byte (offset `+5` of `0xB0003D38` reset-info struct in LMU RAM).
    pub const RESET_REASON_ADDR: usize = 0xB000_3D3D;
    /// Programming-session magic byte 0 (`0xE2`) checked by CBOOT after SW reset.
    pub const PROG_SESSION_MAGIC_0_ADDR: usize = 0xB000_3EB8;
    /// Programming-session magic byte 1 (`0x1D`) checked by CBOOT after SW reset.
    pub const PROG_SESSION_MAGIC_1_ADDR: usize = 0xB000_3EB9;
    /// `put_sp` (`u16`) — Pressure upstream of throttle setpoint (`prs_up_thr` control).
    pub const PUT_SP_ADDR: usize = 0xB000_967A;
    /// `teg_tur_up` (`u16`) — Modeled exhaust gas temperature upstream of turbine (`raw / 32 - 273.15 degC`).
    pub const EGT_TUR_UP_ADDR: usize = 0xB000_969A;
    /// `pv_av_h` (`u16`) — High-resolution accelerator pedal value (`% = raw / 10.24`).
    pub const PEDAL_PV_AV_H_ADDR: usize = 0xB000_984C;
    /// `n` (`u16`) — Engine speed (RPM).
    pub const ENGINE_SPEED_N_ADDR: usize = 0xB000_9C7C;
    /// `tqi_max_ohp` (`u16`, `LMU_RAM`) — Combined exhaust-component OHP indicated torque limit (`Nm = raw / 32`).
    pub const TQI_MAX_OHP_ADDR: usize = 0xB000_AFA8;
    /// `tqi_teg_max_tur` (`u16`, `LMU_RAM`) — Indicated torque limit due to turbine overheating prevention (`Nm = raw / 32`).
    pub const TQI_TEG_MAX_TUR_ADDR: usize = 0xB000_AFAC;
    /// `maf_fg_cyl_ign[0][2]` (`u16`) — Fresh gas mass flow per stroke used for ignition maps.
    pub const IGN_LOAD_MAF_ADDR: usize = 0xB000_BBF4;
    /// `tqi_bas` (`i16`) — Basic indicated engine torque from actual cylinder airmass (`Nm = raw / 32`).
    pub const TQI_BAS_ADDR: usize = 0xB000_D188;
    /// `tqi_sp_slow` (`i16`) — Slow-path indicated torque setpoint (`Nm = raw / 32`).
    pub const TQI_SP_SLOW_ADDR: usize = 0xB000_D2AC;
    /// `lv_bls` (`u8`) — Brake light switch active flag.
    pub const BRAKE_SWITCH_ADDR: usize = 0xD000_065A;
    /// `lv_mil` (`u8`) — Physical MIL / Check Engine Light lamp output flag.
    pub const MIL_LAMP_ADDR: usize = 0xD000_0ACE;
    /// `lv_prs_thr_sp_1_ena` (`u8`) — WOT throttle override gate in `ar_thr_calc`.
    pub const WOT_THR_GATE_ENA_ADDR: usize = 0xD000_0E5C;
    /// `lv_inh_app_det_mis` (`u8`) — Application-specific misfire detection inhibit flag.
    pub const MISFIRE_INHIBIT_ADDR: usize = 0xD000_0FF9;
    /// `lv_clu_swi` (`u8`) — Clutch pedal switch active flag.
    pub const CLUTCH_SWITCH_ADDR: usize = 0xD000_124F;
    /// `fac_afu_ratio` (`u8`) — Alternative fuel (ethanol) content ratio (`0..=128` -> `0%..=100%`).
    pub const ETHANOL_RATIO_ADDR: usize = 0xD001_2662;
    /// `toil` (`u8`) — Engine oil temperature (`degC = raw - 40`).
    pub const OIL_TEMP_TOIL_ADDR: usize = 0xD001_2AAA;
    /// `tco` (`u8`) — Engine coolant temperature (`degC = raw * 0.75 - 48`).
    pub const COOLANT_TEMP_TCO_ADDR: usize = 0xD001_2C00;
    /// `iga_av[0..3]` (`[u8; 4]`) — Applied cylinder-selective final ignition angle (`0.375 deg/LSB`, offset `95`).
    pub const IGA_AV_BASE_ADDR: usize = 0xD001_5234;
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
    /// `vs` (`u8`) — Vehicle speed (`1.0 km/h/LSB`).
    pub const VEHICLE_SPEED_VS_ADDR: usize = 0xD001_632B;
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
    /// Stock BSW GPTA PWM period setter (`fn(channel: u32, period_ticks: u32)`).
    pub const BSW_PWM_SET_PERIOD_ADDR: usize = 0x8009_A41C;
    /// Stock BSW GPTA PWM duty setter (`fn(channel: u32, duty_14: u32)`).
    pub const BSW_PWM_SET_DUTY_ADDR: usize = 0x8009_A44C;
    /// Stock MIL lamp output task updating `lv_mil` (called at `0x808FB426` & `0x80991C66`).
    pub const STOCK_MIL_TASK_ADDR: usize = 0x8008_176C;
    /// Stock dashboard tachometer display update routine (`NDispOptm`, called at `0x80196BD2`).
    pub const STOCK_TACH_DISPLAY_TASK_ADDR: usize = 0x8012_1B78;
    /// Stock `IGSP_final_iga` routine writing `iga_av[0..3]` (called at `0x80161FFC` & `0x80913EE2`).
    pub const STOCK_IGSP_FINAL_IGA_ADDR: usize = 0x8017_F7DC;
    /// Stock `MIS_inhibit` routine writing `lv_inh_app_det_mis` (called at `0x8018FC62`).
    pub const STOCK_MIS_INHIBIT_ADDR: usize = 0x8019_1DEC;
    /// Stock CBOOT application/calibration block-validation routine (called at `0x80801A3C`).
    /// TriCore EABI: `(d4 = boot_arg: u32) -> u32 in d2` (`1` = all blocks valid, `0` = invalid).
    pub const STOCK_CBOOT_VALIDATE_BLOCKS_ADDR: usize = 0x8080_1E4C;
    /// Stock 10 ms cruise-control evaluation routine (called at `0x809343C2`).
    pub const STOCK_CRUISE_TASK_ADDR: usize = 0x808C_4914;
    /// Stock `thr_post` routine updating `lv_prs_thr_sp_1_ena` (called at `0x809168AC`).
    pub const STOCK_THR_POST_ADDR: usize = 0x8091_518C;
    /// Stock `TQSP_Torque_coord` routine writing `tqi_sp_slow` / `tqi_sp` (called at `0x80942B84`).
    pub const STOCK_TQSP_COORD_ADDR: usize = 0x8094_4334;
    /// Stock NVM block default/reset callback (`0x80045B90` slot).
    pub const STOCK_NVM_RESET_ADDR: usize = 0x809A_C43C;
    /// Stock NVM block load callback (`0x80045B84` slot; uses bytes `0..=39`, `40..=103` free).
    pub const STOCK_NVM_LOAD_ADDR: usize = 0x809A_C4F8;
    /// Stock NVM block store callback (`0x80045B88` slot; uses bytes `0..=39`, `40..=103` free).
    pub const STOCK_NVM_STORE_ADDR: usize = 0x809A_C5F8;
    /// Stock ASW software-reset routine (`fn(reset_code: u32)`, e.g. `0x0D01` for prog session).
    pub const STOCK_SW_RESET_ADDR: usize = 0x809E_1DE0;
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

impl RollingAntilagSignals for A05 {
    const VEHICLE_SPEED_VS: RoRamVar<u8> = RoRamVar::new(ram::VEHICLE_SPEED_VS_ADDR);
    const PEDAL_PV_AV_H: RoRamVar<u16> = RoRamVar::new(ram::PEDAL_PV_AV_H_ADDR);
    const OIL_TEMP_TOIL: RoRamVar<u8> = RoRamVar::new(ram::OIL_TEMP_TOIL_ADDR);
    const COOLANT_TEMP_TCO: RoRamVar<u8> = RoRamVar::new(ram::COOLANT_TEMP_TCO_ADDR);
    const EGT_TUR_UP: RoRamVar<u16> = RoRamVar::new(ram::EGT_TUR_UP_ADDR);
    const BRAKE_SWITCH: RoRamVar<u8> = RoRamVar::new(ram::BRAKE_SWITCH_ADDR);
    const CLUTCH_SWITCH: RoRamVar<u8> = RoRamVar::new(ram::CLUTCH_SWITCH_ADDR);
    const IS_MANUAL_TRANS: RoRamVar<u8> = RoRamVar::new(ram::IS_MANUAL_TRANS_ADDR);
    const TQI_BAS: RoRamVar<i16> = RoRamVar::new(ram::TQI_BAS_ADDR);
    const TQI_SP_SLOW: RwRamVar<i16> = RwRamVar::new(ram::TQI_SP_SLOW_ADDR);
    const WOT_THR_GATE_ENA: RwRamVar<u8> = RwRamVar::new(ram::WOT_THR_GATE_ENA_ADDR);
    const IGA_AV_BASE_ADDR: usize = ram::IGA_AV_BASE_ADDR;
    const MISFIRE_INHIBIT: RwRamVar<u8> = RwRamVar::new(ram::MISFIRE_INHIBIT_ADDR);
    const MIL_LAMP: RwRamVar<u8> = RwRamVar::new(ram::MIL_LAMP_ADDR);
}

impl RollingAntilagAsw for A05 {
    const STOCK_TQSP_COORD_ADDR: usize = fns::STOCK_TQSP_COORD_ADDR;
    const STOCK_THR_POST_ADDR: usize = fns::STOCK_THR_POST_ADDR;
    const STOCK_IGSP_FINAL_IGA_ADDR: usize = fns::STOCK_IGSP_FINAL_IGA_ADDR;
    const STOCK_MIS_INHIBIT_ADDR: usize = fns::STOCK_MIS_INHIBIT_ADDR;
    const STOCK_MIL_TASK_ADDR: usize = fns::STOCK_MIL_TASK_ADDR;
}

impl CbootRecovery for A05 {
    const RESET_REASON: RoRamVar<u8> = RoRamVar::new(ram::RESET_REASON_ADDR);
    const FATAL_RESET_MIN: u8 = 0xA4;
    const STOCK_CBOOT_VALIDATE_BLOCKS_ADDR: usize = fns::STOCK_CBOOT_VALIDATE_BLOCKS_ADDR;
}

impl OhpTorqueLimit for A05 {
    const TQI_TEG_MAX_TUR: RoRamVar<u16> = RoRamVar::new(ram::TQI_TEG_MAX_TUR_ADDR);
    const TQI_MAX_OHP: RwRamVar<u16> = RwRamVar::new(ram::TQI_MAX_OHP_ADDR);
}

impl UdsBootControl for A05 {
    const PROG_SESSION_MAGIC_0: RwRamVar<u8> = RwRamVar::new(ram::PROG_SESSION_MAGIC_0_ADDR);
    const PROG_SESSION_MAGIC_1: RwRamVar<u8> = RwRamVar::new(ram::PROG_SESSION_MAGIC_1_ADDR);
    const STOCK_SW_RESET_ADDR: usize = fns::STOCK_SW_RESET_ADDR;
}

impl PneumaticWastegateBsw for A05 {
    const PWM_WG_CHANNEL: u32 = 22;
    const PWM_WG_TIMER_HZ: u32 = 312_500; // 80 MHz / 256 (stock 50 Hz period = 0x186A = 6250)
    const BSW_PWM_SET_DUTY_ADDR: usize = fns::BSW_PWM_SET_DUTY_ADDR;
    const BSW_PWM_SET_PERIOD_ADDR: usize = fns::BSW_PWM_SET_PERIOD_ADDR;
}
