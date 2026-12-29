use crate::*;
use core::mem::{offset_of, size_of};
use simos18::signals::{
    AxisLookupAsw, EngineSignals, FlexFuelAsw, FlexFuelSignals, Map2dLookupAsw, MultiMapAsw,
    MultiMapSignals, RoRamVar, RollingAntilagAsw, RollingAntilagSignals, RwRamVar,
};
use simos18::targets::{A05, S50};
use std::cell::Cell;

thread_local! {
    static MOCK_RPM: Cell<u16> = const { Cell::new(3500) };
    static MOCK_MAF: Cell<u16> = const { Cell::new(1200) };
    static MOCK_GEAR: Cell<u8> = const { Cell::new(3) };
    static MOCK_ETH_RATIO: Cell<u8> = const { Cell::new(0) };
    static MOCK_CRUISE_OFF: Cell<bool> = const { Cell::new(false) };
    static MOCK_CRUISE_RESU: Cell<bool> = const { Cell::new(false) };
    static MOCK_CRUISE_SET: Cell<bool> = const { Cell::new(false) };
    static MOCK_CRUISE_UP: Cell<bool> = const { Cell::new(false) };
    static MOCK_CRUISE_DOWN: Cell<bool> = const { Cell::new(false) };
    static MOCK_CRUISE_MAIN: Cell<bool> = const { Cell::new(false) };
    static MOCK_VLC_STATE: Cell<u8> = const { Cell::new(0) };
    static MOCK_TACH_OUT: Cell<u16> = const { Cell::new(0) };
    static MOCK_STOCK_PUT_SP: Cell<u16> = const { Cell::new(36000) };
    static MOCK_STOCK_U16_MAP: Cell<u16> = const { Cell::new(2048) };
    static MOCK_STOCK_U8_MAP: Cell<u8> = const { Cell::new(128) };
    static MOCK_CRUISE_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_TACH_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_NVM_LOAD_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_NVM_STORE_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_NVM_RESET_CALLS: Cell<u32> = const { Cell::new(0) };

    // Rolling Antilag mocks
    static MOCK_SPEED_KPH: Cell<u8> = const { Cell::new(80) };
    static MOCK_PEDAL_PV_AV_H: Cell<u16> = const { Cell::new(1024) };
    static MOCK_OIL_TEMP: Cell<u8> = const { Cell::new(130) };       // 90 degC
    static MOCK_COOLANT_TEMP: Cell<u8> = const { Cell::new(184) };   // 90 degC
    static MOCK_EGT_TUR_UP: Cell<u16> = const { Cell::new(31_141) }; // 700 degC
    static MOCK_BRAKE: Cell<bool> = const { Cell::new(false) };
    static MOCK_CLUTCH: Cell<bool> = const { Cell::new(false) };
    static MOCK_IS_MT: Cell<bool> = const { Cell::new(false) };
    static MOCK_TQI_BAS: Cell<i16> = const { Cell::new(7040) };      // 220 Nm
    static MOCK_STOCK_TQI_SLOW: Cell<i16> = const { Cell::new(30_400) }; // 950 Nm mooned
    static MOCK_TQI_SP_SLOW: Cell<i16> = const { Cell::new(30_400) };
    static MOCK_WOT_GATE_ENA: Cell<u8> = const { Cell::new(1) };
    static MOCK_STOCK_IGA_AV: Cell<[u8; 4]> = const { Cell::new([127, 127, 127, 127]) }; // +12 degBTDC
    static MOCK_IGA_AV: Cell<[u8; 4]> = const { Cell::new([127, 127, 127, 127]) };
    static MOCK_MIS_INH: Cell<u8> = const { Cell::new(0) };
    static MOCK_STOCK_MIL: Cell<u8> = const { Cell::new(0) };
    static MOCK_MIL_LAMP: Cell<u8> = const { Cell::new(0) };
    static MOCK_TQSP_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_THR_POST_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_IGA_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_MIS_CALLS: Cell<u32> = const { Cell::new(0) };
    static MOCK_MIL_CALLS: Cell<u32> = const { Cell::new(0) };
}

struct MockEcu;

impl EngineSignals for MockEcu {
    const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(0);
    const PUT_SP: RoRamVar<u16> = RoRamVar::new(0);

    unsafe fn read_engine_speed_n() -> u16 {
        MOCK_RPM.with(Cell::get)
    }
}

impl MultiMapSignals for MockEcu {
    const ACTUAL_GEAR: RoRamVar<u8> = RoRamVar::new(0);
    const CRUISE_DOWN: RoRamVar<u8> = RoRamVar::new(0);
    const CRUISE_MAIN: RoRamVar<u8> = RoRamVar::new(0);
    const CRUISE_OFF: RoRamVar<u8> = RoRamVar::new(0);
    const CRUISE_RESU: RoRamVar<u8> = RoRamVar::new(0);
    const CRUISE_SET: RoRamVar<u8> = RoRamVar::new(0);
    const CRUISE_UP: RoRamVar<u8> = RoRamVar::new(0);
    const VLC_STATE: RoRamVar<u8> = RoRamVar::new(0);
    const TACH_DISPLAY_N: RwRamVar<u16> = RwRamVar::new(0);

    unsafe fn read_actual_gear() -> u8 {
        MOCK_GEAR.with(Cell::get)
    }
    unsafe fn read_cruise_down() -> bool {
        MOCK_CRUISE_DOWN.with(Cell::get)
    }
    unsafe fn read_cruise_main() -> bool {
        MOCK_CRUISE_MAIN.with(Cell::get)
    }
    unsafe fn read_cruise_off() -> bool {
        MOCK_CRUISE_OFF.with(Cell::get)
    }
    unsafe fn read_cruise_resu() -> bool {
        MOCK_CRUISE_RESU.with(Cell::get)
    }
    unsafe fn read_cruise_set() -> bool {
        MOCK_CRUISE_SET.with(Cell::get)
    }
    unsafe fn read_cruise_up() -> bool {
        MOCK_CRUISE_UP.with(Cell::get)
    }
    unsafe fn read_vlc_state() -> u8 {
        MOCK_VLC_STATE.with(Cell::get)
    }
    unsafe fn write_tach_display_n(raw_quarter_rpm: u16) {
        MOCK_TACH_OUT.with(|c| c.set(raw_quarter_rpm));
    }
}

impl FlexFuelSignals for MockEcu {
    const ETHANOL_RATIO: RoRamVar<u8> = RoRamVar::new(0);
    const IGN_LOAD_MAF: RoRamVar<u16> = RoRamVar::new(0);

    unsafe fn read_ethanol_ratio() -> u8 {
        MOCK_ETH_RATIO.with(Cell::get)
    }
    unsafe fn read_ign_load_maf() -> u16 {
        MOCK_MAF.with(Cell::get)
    }
}

impl AxisLookupAsw for MockEcu {
    const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0;

    unsafe fn srv_axis_lookup_u16(_axis_ptr: *const u16, distrib_out: *mut u8, _x: u16) {
        unsafe { *distrib_out = 0 };
    }
}

impl Map2dLookupAsw for MockEcu {
    const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = 0;

    unsafe fn srv_map_2d_lookup_u16(
        map_ptr: *const u16,
        _x_dist: *const u8,
        _y_dist: *const u8,
    ) -> u16 {
        // For flex tables (e.g., lambda_adder), return element 0 unless it's a stock map sentinel.
        let first = unsafe { *map_ptr };
        if first == 0xFFFF {
            MOCK_STOCK_PUT_SP.with(Cell::get)
        } else if first == 0xFFFE {
            MOCK_STOCK_U16_MAP.with(Cell::get)
        } else {
            first
        }
    }
}

impl FlexFuelAsw for MockEcu {
    const SRV_MAP_2D_LOOKUP_U8_ADDR: usize = 0;
    const SRV_AXIS_MAP_2D_LOOKUP_U8_ADDR: usize = 0;
    const IGN_N_AXIS_ADDR: usize = 0;
    const IGN_MAF_AXIS_ADDR: usize = 0;

    unsafe fn srv_map_2d_lookup_u8(
        map_ptr: *const u8,
        _x_dist: *const u8,
        _y_dist: *const u8,
    ) -> u8 {
        let first = unsafe { *map_ptr };
        if first == 0xFE {
            MOCK_STOCK_U8_MAP.with(Cell::get)
        } else {
            first
        }
    }

    unsafe fn srv_axis_map_2d_lookup_u8(
        _map_ptr: *const u8,
        _x_axis_ptr: *const u8,
        _y_axis_ptr: *const u16,
        _x_u8_zext: u32,
        _y_u16_zext: u32,
    ) -> u8 {
        MOCK_STOCK_U8_MAP.with(Cell::get)
    }
}

impl MultiMapAsw for MockEcu {
    const STOCK_CRUISE_TASK_ADDR: usize = 0;
    const STOCK_TACH_DISPLAY_TASK_ADDR: usize = 0;
    const STOCK_NVM_LOAD_ADDR: usize = 0;
    const STOCK_NVM_STORE_ADDR: usize = 0;
    const STOCK_NVM_RESET_ADDR: usize = 0;

    unsafe fn call_stock_cruise_task() {
        MOCK_CRUISE_CALLS.with(|c| c.set(c.get() + 1));
    }
    unsafe fn call_stock_tach_display_task() {
        MOCK_TACH_CALLS.with(|c| c.set(c.get() + 1));
        MOCK_TACH_OUT.with(|c| c.set(8800));
    }
    unsafe fn call_stock_nvm_load(_nvm_buf: *const u16) {
        MOCK_NVM_LOAD_CALLS.with(|c| c.set(c.get() + 1));
    }
    unsafe fn call_stock_nvm_store(_nvm_buf: *mut u16) {
        MOCK_NVM_STORE_CALLS.with(|c| c.set(c.get() + 1));
    }
    unsafe fn call_stock_nvm_reset() {
        MOCK_NVM_RESET_CALLS.with(|c| c.set(c.get() + 1));
    }
}

impl RollingAntilagSignals for MockEcu {
    const VEHICLE_SPEED_VS: RoRamVar<u8> = RoRamVar::new(0);
    const PEDAL_PV_AV_H: RoRamVar<u16> = RoRamVar::new(0);
    const OIL_TEMP_TOIL: RoRamVar<u8> = RoRamVar::new(0);
    const COOLANT_TEMP_TCO: RoRamVar<u8> = RoRamVar::new(0);
    const EGT_TUR_UP: RoRamVar<u16> = RoRamVar::new(0);
    const BRAKE_SWITCH: RoRamVar<u8> = RoRamVar::new(0);
    const CLUTCH_SWITCH: RoRamVar<u8> = RoRamVar::new(0);
    const IS_MANUAL_TRANS: RoRamVar<u8> = RoRamVar::new(0);
    const TQI_BAS: RoRamVar<i16> = RoRamVar::new(0);
    const TQI_SP_SLOW: RwRamVar<i16> = RwRamVar::new(0);
    const WOT_THR_GATE_ENA: RwRamVar<u8> = RwRamVar::new(0);
    const IGA_AV_BASE_ADDR: usize = 0;
    const MISFIRE_INHIBIT: RwRamVar<u8> = RwRamVar::new(0);
    const MIL_LAMP: RwRamVar<u8> = RwRamVar::new(0);

    unsafe fn read_vehicle_speed_vs() -> u8 {
        MOCK_SPEED_KPH.with(Cell::get)
    }
    unsafe fn read_pedal_pv_av_h() -> u16 {
        MOCK_PEDAL_PV_AV_H.with(Cell::get)
    }
    unsafe fn read_oil_temp_toil() -> u8 {
        MOCK_OIL_TEMP.with(Cell::get)
    }
    unsafe fn read_coolant_temp_tco() -> u8 {
        MOCK_COOLANT_TEMP.with(Cell::get)
    }
    unsafe fn read_egt_tur_up() -> u16 {
        MOCK_EGT_TUR_UP.with(Cell::get)
    }
    unsafe fn read_brake_switch() -> bool {
        MOCK_BRAKE.with(Cell::get)
    }
    unsafe fn read_clutch_switch() -> bool {
        MOCK_CLUTCH.with(Cell::get)
    }
    unsafe fn read_is_manual_trans() -> bool {
        MOCK_IS_MT.with(Cell::get)
    }
    unsafe fn read_tqi_bas() -> i16 {
        MOCK_TQI_BAS.with(Cell::get)
    }
    unsafe fn read_tqi_sp_slow() -> i16 {
        MOCK_TQI_SP_SLOW.with(Cell::get)
    }
    unsafe fn write_tqi_sp_slow(raw_tqi: i16) {
        MOCK_TQI_SP_SLOW.with(|c| c.set(raw_tqi));
    }
    unsafe fn write_wot_thr_gate_ena(val: u8) {
        MOCK_WOT_GATE_ENA.with(|c| c.set(val));
    }
    unsafe fn read_iga_av(cyl: usize) -> u8 {
        MOCK_IGA_AV.with(|c| c.get()[cyl])
    }
    unsafe fn write_iga_av(cyl: usize, raw_iga: u8) {
        MOCK_IGA_AV.with(|c| {
            let mut arr = c.get();
            arr[cyl] = raw_iga;
            c.set(arr);
        });
    }
    unsafe fn write_misfire_inhibit(val: u8) {
        MOCK_MIS_INH.with(|c| c.set(val));
    }
    unsafe fn read_mil_lamp() -> u8 {
        MOCK_MIL_LAMP.with(Cell::get)
    }
    unsafe fn write_mil_lamp(val: u8) {
        MOCK_MIL_LAMP.with(|c| c.set(val));
    }
}

impl RollingAntilagAsw for MockEcu {
    const STOCK_TQSP_COORD_ADDR: usize = 0;
    const STOCK_THR_POST_ADDR: usize = 0;
    const STOCK_IGSP_FINAL_IGA_ADDR: usize = 0;
    const STOCK_MIS_INHIBIT_ADDR: usize = 0;
    const STOCK_MIL_TASK_ADDR: usize = 0;

    unsafe fn call_stock_tqsp_coord() {
        MOCK_TQSP_CALLS.with(|c| c.set(c.get() + 1));
        MOCK_TQI_SP_SLOW.with(|c| c.set(MOCK_STOCK_TQI_SLOW.with(Cell::get)));
    }
    unsafe fn call_stock_thr_post() {
        MOCK_THR_POST_CALLS.with(|c| c.set(c.get() + 1));
        MOCK_WOT_GATE_ENA.with(|c| c.set(1));
    }
    unsafe fn call_stock_igsp_final_iga() {
        MOCK_IGA_CALLS.with(|c| c.set(c.get() + 1));
        MOCK_IGA_AV.with(|c| c.set(MOCK_STOCK_IGA_AV.with(Cell::get)));
    }
    unsafe fn call_stock_mis_inhibit() {
        MOCK_MIS_CALLS.with(|c| c.set(c.get() + 1));
        MOCK_MIS_INH.with(|c| c.set(0));
    }
    unsafe fn call_stock_mil_task() {
        MOCK_MIL_CALLS.with(|c| c.set(c.get() + 1));
        MOCK_MIL_LAMP.with(|c| c.set(MOCK_STOCK_MIL.with(Cell::get)));
    }
}

fn reset_mocks() {
    MOCK_RPM.with(|c| c.set(2200));
    MOCK_MAF.with(|c| c.set(1200));
    MOCK_GEAR.with(|c| c.set(3));
    MOCK_ETH_RATIO.with(|c| c.set(0));
    MOCK_CRUISE_OFF.with(|c| c.set(false));
    MOCK_CRUISE_RESU.with(|c| c.set(false));
    MOCK_CRUISE_SET.with(|c| c.set(false));
    MOCK_CRUISE_UP.with(|c| c.set(false));
    MOCK_CRUISE_DOWN.with(|c| c.set(false));
    MOCK_CRUISE_MAIN.with(|c| c.set(false));
    MOCK_VLC_STATE.with(|c| c.set(0));
    MOCK_TACH_OUT.with(|c| c.set(0));
    MOCK_STOCK_PUT_SP.with(|c| c.set(38000));
    MOCK_STOCK_U16_MAP.with(|c| c.set(2048));
    MOCK_STOCK_U8_MAP.with(|c| c.set(128));
    MOCK_CRUISE_CALLS.with(|c| c.set(0));
    MOCK_TACH_CALLS.with(|c| c.set(0));
    MOCK_NVM_LOAD_CALLS.with(|c| c.set(0));
    MOCK_NVM_STORE_CALLS.with(|c| c.set(0));
    MOCK_NVM_RESET_CALLS.with(|c| c.set(0));

    MOCK_SPEED_KPH.with(|c| c.set(80));
    MOCK_PEDAL_PV_AV_H.with(|c| c.set(1024));
    MOCK_OIL_TEMP.with(|c| c.set(130));
    MOCK_COOLANT_TEMP.with(|c| c.set(184));
    MOCK_EGT_TUR_UP.with(|c| c.set(31_141));
    MOCK_BRAKE.with(|c| c.set(false));
    MOCK_CLUTCH.with(|c| c.set(false));
    MOCK_IS_MT.with(|c| c.set(false));
    MOCK_TQI_BAS.with(|c| c.set(7040));
    MOCK_STOCK_TQI_SLOW.with(|c| c.set(30_400));
    MOCK_TQI_SP_SLOW.with(|c| c.set(30_400));
    MOCK_WOT_GATE_ENA.with(|c| c.set(1));
    MOCK_STOCK_IGA_AV.with(|c| c.set([127, 127, 127, 127]));
    MOCK_IGA_AV.with(|c| c.set([127, 127, 127, 127]));
    MOCK_MIS_INH.with(|c| c.set(0));
    MOCK_STOCK_MIL.with(|c| c.set(0));
    MOCK_MIL_LAMP.with(|c| c.set(0));
    MOCK_TQSP_CALLS.with(|c| c.set(0));
    MOCK_THR_POST_CALLS.with(|c| c.set(0));
    MOCK_IGA_CALLS.with(|c| c.set(0));
    MOCK_MIS_CALLS.with(|c| c.set(0));
    MOCK_MIL_CALLS.with(|c| c.set(0));
}

#[test]
fn binary_layout_of_cal_and_state_is_packed_and_xdf_stable() {
    #[cfg(feature = "target-a05")]
    let (
        exp_flex_size,
        exp_cal_size,
        exp_ral_off,
        exp_flex_mpi_off,
        exp_flex_eth_off,
        exp_flex_w_off,
        exp_flex_en_off,
    ) = (
        826usize, 1928usize, 0x72Cusize, 0x2A0usize, 0x2F0usize, 0x2F8usize, 0x320usize,
    );
    #[cfg(not(feature = "target-a05"))]
    let (
        exp_flex_size,
        exp_cal_size,
        exp_ral_off,
        exp_flex_mpi_off,
        exp_flex_eth_off,
        exp_flex_w_off,
        exp_flex_en_off,
    ) = (
        794usize, 1896usize, 0x70Cusize, 0x280usize, 0x2D0usize, 0x2D8usize, 0x300usize,
    );

    assert_eq!(size_of::<FlexMapEnables>(), 5);
    assert_eq!(size_of::<FlexFuelCal>(), exp_flex_size);
    assert_eq!(size_of::<RalCal>(), 92);
    assert_eq!(size_of::<MultiMapCal>(), exp_cal_size);

    assert_eq!(offset_of!(MultiMapCal, map_count), 0x00);
    assert_eq!(offset_of!(MultiMapCal, default_map), 0x01);
    assert_eq!(offset_of!(MultiMapCal, switch_trigger), 0x02);
    assert_eq!(offset_of!(MultiMapCal, debounce_ticks), 0x03);
    assert_eq!(offset_of!(MultiMapCal, enter_hold_ticks), 0x04);
    assert_eq!(offset_of!(MultiMapCal, menu_timeout_ticks), 0x06);
    assert_eq!(offset_of!(MultiMapCal, tach_step_raw), 0x08);
    assert_eq!(offset_of!(MultiMapCal, put_sp_x_n_rpm), 0x0A);
    assert_eq!(offset_of!(MultiMapCal, put_sp_y_gear), 0x22);
    assert_eq!(offset_of!(MultiMapCal, put_sp_maps), 0x32);
    assert_eq!(offset_of!(MultiMapCal, flex), 0x3F2);
    assert_eq!(offset_of!(MultiMapCal, ral), exp_ral_off);

    assert_eq!(offset_of!(FlexFuelCal, put_sp_adder), 0x000);
    assert_eq!(offset_of!(FlexFuelCal, lambda_adder), 0x0C0);
    assert_eq!(offset_of!(FlexFuelCal, ign_adder), 0x180);
    assert_eq!(offset_of!(FlexFuelCal, mpi_adder), exp_flex_mpi_off);
    assert_eq!(offset_of!(FlexFuelCal, eth_axis), exp_flex_eth_off);
    assert_eq!(offset_of!(FlexFuelCal, weights), exp_flex_w_off);
    assert_eq!(offset_of!(FlexFuelCal, map_enables), exp_flex_en_off);

    // Verify RalCal zero-padding layout matches patch.s50.json (+0x70C) / patch.a05.json (+0x72C).
    assert_eq!(offset_of!(RalCal, boost_rpm_axis), 0x00);
    assert_eq!(offset_of!(RalCal, boost_target_vs_rpm), 0x0C);
    assert_eq!(offset_of!(RalCal, ign_egt_axis), 0x18);
    assert_eq!(offset_of!(RalCal, min_pedal_enter), 0x20);
    assert_eq!(offset_of!(RalCal, min_pedal_hold), 0x22);
    assert_eq!(offset_of!(RalCal, min_rpm), 0x24);
    assert_eq!(offset_of!(RalCal, max_rpm), 0x26);
    assert_eq!(offset_of!(RalCal, overspeed_abort_rpm), 0x28);
    assert_eq!(offset_of!(RalCal, max_egt_abort), 0x2A);
    assert_eq!(offset_of!(RalCal, max_duration_ticks), 0x2C);
    assert_eq!(offset_of!(RalCal, cooldown_ticks), 0x2E);
    assert_eq!(offset_of!(RalCal, init_tqi_slow), 0x30);
    assert_eq!(offset_of!(RalCal, min_tqi_slow), 0x32);
    assert_eq!(offset_of!(RalCal, max_tqi_slow), 0x34);
    assert_eq!(offset_of!(RalCal, tqi_kp), 0x36);
    assert_eq!(offset_of!(RalCal, tqi_ki), 0x38);
    assert_eq!(offset_of!(RalCal, rpm_deadband), 0x3A);
    assert_eq!(offset_of!(RalCal, tqi_slew_down), 0x3C);
    assert_eq!(offset_of!(RalCal, tqi_slew_up), 0x3E);
    assert_eq!(offset_of!(RalCal, tqi_release_slew), 0x40);
    assert_eq!(offset_of!(RalCal, lambda_ceiling), 0x42);
    assert_eq!(offset_of!(RalCal, map_enables), 0x44);
    assert_eq!(offset_of!(RalCal, trigger_mode), 0x49);
    assert_eq!(offset_of!(RalCal, mil_blink_enable), 0x4A);
    assert_eq!(offset_of!(RalCal, min_speed_kph), 0x4B);
    assert_eq!(offset_of!(RalCal, max_speed_kph), 0x4C);
    assert_eq!(offset_of!(RalCal, min_oil_temp), 0x4D);
    assert_eq!(offset_of!(RalCal, min_coolant_temp), 0x4E);
    assert_eq!(offset_of!(RalCal, ign_base_vs_egt), 0x4F);
    assert_eq!(offset_of!(RalCal, ign_min_floor), 0x53);
    assert_eq!(offset_of!(RalCal, ign_kp), 0x54);
    assert_eq!(offset_of!(RalCal, ign_max_trim), 0x55);
    assert_eq!(offset_of!(RalCal, ramp_in_ticks), 0x56);
    assert_eq!(offset_of!(RalCal, ramp_out_ticks), 0x57);
    assert_eq!(offset_of!(RalCal, mis_tail_ticks), 0x58);

    assert_eq!(size_of::<FlexFuelState>(), 16);
    assert_eq!(size_of::<RalState>(), 28);
    assert_eq!(size_of::<MultiMapState>(), 60);
    assert_eq!(offset_of!(MultiMapState, magic), 0x00);
    assert_eq!(offset_of!(MultiMapState, active_map), 0x04);
    assert_eq!(offset_of!(MultiMapState, pending_map), 0x05);
    assert_eq!(offset_of!(MultiMapState, menu_ticks), 0x0C);
    assert_eq!(offset_of!(MultiMapState, last_map_put_sp), 0x0E);
    assert_eq!(offset_of!(MultiMapState, flex), 0x10);
    assert_eq!(offset_of!(MultiMapState, ral), 0x20);
}

#[test]
fn target_ram_descriptors_match_s50_and_a05_oem_a2ls() {
    assert_eq!(<S50 as MultiMapSignals>::ACTUAL_GEAR.addr(), 0xD000_F39A);
    assert_eq!(<S50 as MultiMapSignals>::CRUISE_OFF.addr(), 0xD000_EEDF);
    assert_eq!(<S50 as MultiMapSignals>::CRUISE_UP.addr(), 0xD000_EEE2);
    assert_eq!(<S50 as MultiMapSignals>::CRUISE_DOWN.addr(), 0xD000_EEDD);
    assert_eq!(<S50 as MultiMapSignals>::TACH_DISPLAY_N.addr(), 0xD001_B308);
    assert_eq!(<S50 as FlexFuelSignals>::ETHANOL_RATIO.addr(), 0xD000_C1C5);
    assert_eq!(<S50 as FlexFuelSignals>::IGN_LOAD_MAF.addr(), 0xD001_3E5A);

    assert_eq!(
        <S50 as RollingAntilagSignals>::VEHICLE_SPEED_VS.addr(),
        0xD000_F3C8
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::PEDAL_PV_AV_H.addr(),
        0xD001_2028
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::OIL_TEMP_TOIL.addr(),
        0xD000_C5AE
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::COOLANT_TEMP_TCO.addr(),
        0xD000_C6F5
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::EGT_TUR_UP.addr(),
        0xD001_1F10
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::BRAKE_SWITCH.addr(),
        0xD000_0C02
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::CLUTCH_SWITCH.addr(),
        0xD000_16D4
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::IS_MANUAL_TRANS.addr(),
        0xB001_FF04
    );
    assert_eq!(<S50 as RollingAntilagSignals>::TQI_BAS.addr(), 0xD001_5370);
    assert_eq!(
        <S50 as RollingAntilagSignals>::TQI_SP_SLOW.addr(),
        0xD001_548E
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::WOT_THR_GATE_ENA.addr(),
        0xD000_1361
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::IGA_AV_BASE_ADDR,
        0xD000_E598
    );
    assert_eq!(
        <S50 as RollingAntilagSignals>::MISFIRE_INHIBIT.addr(),
        0xD000_14B3
    );
    assert_eq!(<S50 as RollingAntilagSignals>::MIL_LAMP.addr(), 0xD000_1040);

    assert_eq!(<A05 as MultiMapSignals>::ACTUAL_GEAR.addr(), 0xD001_62F7);
    assert_eq!(<A05 as MultiMapSignals>::CRUISE_OFF.addr(), 0xD001_5DA0);
    assert_eq!(<A05 as MultiMapSignals>::CRUISE_UP.addr(), 0xD001_5DA3);
    assert_eq!(<A05 as MultiMapSignals>::CRUISE_DOWN.addr(), 0xD001_5D9E);
    assert_eq!(<A05 as MultiMapSignals>::TACH_DISPLAY_N.addr(), 0xD001_A0C8);

    assert_eq!(
        <A05 as RollingAntilagSignals>::VEHICLE_SPEED_VS.addr(),
        0xD001_632B
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::PEDAL_PV_AV_H.addr(),
        0xB000_984C
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::OIL_TEMP_TOIL.addr(),
        0xD001_2AAA
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::COOLANT_TEMP_TCO.addr(),
        0xD001_2C00
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::EGT_TUR_UP.addr(),
        0xB000_969A
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::BRAKE_SWITCH.addr(),
        0xD000_065A
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::CLUTCH_SWITCH.addr(),
        0xD000_124F
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::IS_MANUAL_TRANS.addr(),
        0xB000_1B68
    );
    assert_eq!(<A05 as RollingAntilagSignals>::TQI_BAS.addr(), 0xB000_D188);
    assert_eq!(
        <A05 as RollingAntilagSignals>::TQI_SP_SLOW.addr(),
        0xB000_D2AC
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::WOT_THR_GATE_ENA.addr(),
        0xD000_0E5C
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::IGA_AV_BASE_ADDR,
        0xD001_5234
    );
    assert_eq!(
        <A05 as RollingAntilagSignals>::MISFIRE_INHIBIT.addr(),
        0xD000_0FF9
    );
    assert_eq!(<A05 as RollingAntilagSignals>::MIL_LAMP.addr(), 0xD000_0ACE);
}

#[test]
fn cold_boot_garbage_ram_self_heals_and_nvm_persists_across_ignition_cycles() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.default_map = 1;

    let mut state = MultiMapState {
        magic: 0xDEAD_BEEF,
        active_map: 99,
        pending_map: 77,
        up_debounce: 12,
        down_debounce: 34,
        set_debounce: 56,
        entry_latched: 1,
        enter_hold_count: 999,
        menu_ticks: 888,
        last_map_put_sp: 555,
        flex: FlexFuelState {
            ethanol_ratio: 255,
            weights: [99; FLEX_NUM_WEIGHTS],
            last_ign_adder: 1,
            last_mpi_adder: 2,
            last_ign_temp_fac: 3,
            _pad: 4,
            last_put_sp_delta: -999,
            last_lambda_delta: 888,
            _reserved: 777,
        },
        ral: RalState {
            tqi_i_acc: 123_456,
            n_filt: 4444,
            target_rpm: 3333,
            active_ticks: 99,
            cooldown_ticks: 88,
            tqi_slow_cap: 7777,
            last_stock_tqi_slow: 6666,
            phase: RAL_PHASE_ACTIVE,
            ramp_weight: 200,
            thr_cap_active: 1,
            mis_tail_ticks: 55,
            base_ign_raw: 40,
            button_lockout: 1,
            n_filt_init: 1,
            mil_blink_div: 7,
            mil_blink_active: 1,
            mil_blink_phase: 1,
            last_ign_applied: 30,
            abort_reason: 9,
        },
    };

    let mut nvm_block = [0u16; 52];
    unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
    assert_eq!(state.magic, STATE_MAGIC);
    assert_eq!(state.active_map, 1);
    assert_eq!(state.menu_ticks, 0);
    assert_eq!(state.flex.weights[WEIGHT_IGN_TEMP_FAC], FLEX_WEIGHT_UNITY);
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);
    assert_eq!(state.ral.ramp_weight, 0);
    assert_eq!(state.ral.thr_cap_active, 0);
    assert_eq!(state.ral.mil_blink_active, 0);
    assert_eq!(MOCK_NVM_LOAD_CALLS.with(Cell::get), 1);

    for (i, slot) in nvm_block[..20].iter_mut().enumerate() {
        *slot = 0x1100 + i as u16;
    }
    state.active_map = 3;
    unsafe { run_nvm_store::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_mut_ptr()) };
    assert_eq!(MOCK_NVM_STORE_CALLS.with(Cell::get), 1);
    assert_eq!(nvm_block[NVM_SLOT_U16_INDEX], NVM_TAG_VALUE | 3);
    for (i, &slot) in nvm_block[..20].iter().enumerate() {
        assert_eq!(slot, 0x1100 + i as u16, "corrupted stock NVM word {i}");
    }

    state.magic = 0;
    state.active_map = 0;
    unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
    assert_eq!(state.active_map, 3);

    cal.map_count = 3;
    unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
    assert_eq!(state.active_map, 1);

    state.active_map = 2;
    unsafe { run_nvm_reset::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.active_map, 1);
    assert_eq!(MOCK_NVM_RESET_CALLS.with(Cell::get), 1);
}

#[test]
fn cruise_cancel_hold_navigates_maps_updates_tach_and_commits_on_timeout_or_set() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.enter_hold_ticks = 10;
    cal.menu_timeout_ticks = 20;
    cal.debounce_ticks = 3;

    let mut state = MultiMapState::zeroed();

    MOCK_CRUISE_OFF.with(|c| c.set(true));
    for _ in 0..9 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.menu_ticks, 0);
    MOCK_CRUISE_OFF.with(|c| c.set(false));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.enter_hold_count, 0);

    unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_TACH_OUT.with(Cell::get), 8800);

    MOCK_CRUISE_OFF.with(|c| c.set(true));
    for _ in 0..10 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.menu_ticks, 20);
    assert_eq!(state.pending_map, 0);
    unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_TACH_OUT.with(Cell::get), DEFAULT_TACH_STEP_RAW);

    MOCK_CRUISE_OFF.with(|c| c.set(false));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.entry_latched, 0);

    for expected_slot in [1u8, 2u8] {
        MOCK_CRUISE_UP.with(|c| c.set(true));
        for _ in 0..6 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        assert_eq!(state.pending_map, expected_slot);
        assert_eq!(state.active_map, 0);
        unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(
            MOCK_TACH_OUT.with(Cell::get),
            (expected_slot as u16 + 1) * DEFAULT_TACH_STEP_RAW
        );

        MOCK_CRUISE_UP.with(|c| c.set(false));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }

    MOCK_CRUISE_DOWN.with(|c| c.set(true));
    for _ in 0..3 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    MOCK_CRUISE_DOWN.with(|c| c.set(false));
    assert_eq!(state.pending_map, 1);

    let cruise_calls_before = MOCK_CRUISE_CALLS.with(Cell::get);
    while state.menu_ticks > 0 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(MOCK_CRUISE_CALLS.with(Cell::get), cruise_calls_before);
    assert_eq!(state.active_map, 1);
    unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_TACH_OUT.with(Cell::get), 8800);

    MOCK_CRUISE_OFF.with(|c| c.set(true));
    for _ in 0..10 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    MOCK_CRUISE_OFF.with(|c| c.set(false));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };

    for _ in 0..2 {
        MOCK_CRUISE_UP.with(|c| c.set(true));
        for _ in 0..3 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        MOCK_CRUISE_UP.with(|c| c.set(false));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.pending_map, 3);

    MOCK_CRUISE_SET.with(|c| c.set(true));
    for _ in 0..3 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.menu_ticks, 0);
    assert_eq!(state.active_map, 3);
}

#[test]
fn active_vlc_cruise_control_is_not_interrupted_while_menu_open() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.enter_hold_ticks = 4;
    cal.menu_timeout_ticks = 30;

    let mut state = MultiMapState::zeroed();

    MOCK_CRUISE_OFF.with(|c| c.set(true));
    for _ in 0..4 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert!(state.menu_ticks > 0);
    MOCK_CRUISE_OFF.with(|c| c.set(false));

    let calls_inactive = MOCK_CRUISE_CALLS.with(Cell::get);
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_CRUISE_CALLS.with(Cell::get), calls_inactive);

    MOCK_VLC_STATE.with(|c| c.set(VLC_STATE_ACTIVE_CONTROL));
    MOCK_CRUISE_MAIN.with(|c| c.set(true));
    let before = MOCK_CRUISE_CALLS.with(Cell::get);
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_CRUISE_CALLS.with(Cell::get), before + 1);
}

#[test]
fn put_sp_per_map_interpolates_rpm_and_gear_and_preserves_part_throttle() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    let mut state = MultiMapState::zeroed();

    cal.put_sp_maps[0] = [[20_000; PUT_SP_X_LEN]; PUT_SP_Y_LEN];
    for (x, val) in cal.put_sp_maps[1][1].iter_mut().enumerate() {
        *val = if x <= 2 { 22_000 } else { 24_000 };
    }
    for (x, val) in cal.put_sp_maps[1][2].iter_mut().enumerate() {
        *val = if x <= 2 { 26_000 } else { 28_000 };
    }
    for gear_row in cal.put_sp_maps[1].iter_mut().skip(3) {
        for (x, val) in gear_row.iter_mut().enumerate() {
            *val = if x <= 2 { 32_000 } else { 36_000 };
        }
    }

    let stock_sentinel = [0xFFFFu16; 4];
    let dummy_dist = [0u8; 4];

    MOCK_STOCK_PUT_SP.with(|c| c.set(38_000));
    MOCK_RPM.with(|c| c.set(3250));
    MOCK_GEAR.with(|c| c.set(3));
    let out_m0 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_m0, 20_000);
    assert_eq!(state.last_map_put_sp, 20_000);

    state.active_map = 1;

    MOCK_GEAR.with(|c| c.set(1));
    let out_g1 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_g1, 23_000);

    MOCK_GEAR.with(|c| c.set(2));
    let out_g2 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_g2, 27_000);

    MOCK_GEAR.with(|c| c.set(3));
    let out_g3 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_g3, 34_000);

    MOCK_GEAR.with(|c| c.set(15));
    let out_g15 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_g15, 34_000);

    MOCK_STOCK_PUT_SP.with(|c| c.set(9_500));
    let out_pt = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_pt, 9_500);
    assert_eq!(state.last_map_put_sp, 34_000);
}

#[test]
fn flex_fuel_weights_interpolate_ethanol_content_and_scale_all_six_channels() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    let mut state = MultiMapState::zeroed();

    // Enable all flex channels on Map 0; leave Map 1 disabled to test per-map gating.
    cal.flex.map_enables[0] = FlexMapEnables::all_enabled();
    cal.flex.map_enables[1] = FlexMapEnables::disabled();

    // Map 0 base put_sp = 24,000 raw; flex put_sp adder = +4,000 raw (32768 + 4000).
    cal.put_sp_maps[0] = [[24_000; PUT_SP_X_LEN]; PUT_SP_Y_LEN];
    cal.flex.put_sp_adder = [[FLEX_U16_ZERO_OFFSET + 4_000; PUT_SP_X_LEN]; PUT_SP_Y_LEN];

    // Flex ignition adder = +16 raw (+6.0 deg -> 95 + 16 = 111).
    cal.flex.ign_adder = [FLEX_IGN_ZERO_OFFSET + 16; FLEX_IGN_LEN];

    // Flex lambda adder = -200 raw (richer -> 32768 - 200).
    cal.flex.lambda_adder = [FLEX_U16_ZERO_OFFSET - 200; FLEX_LAMBDA_LEN];

    // Flex MPI split factor adder = +20 raw (128 + 20 = 148; 2x step -> +40 at weight 1.0).
    cal.flex.mpi_adder = [FLEX_MPI_ZERO_OFFSET + 20; FLEX_MPI_LEN];

    // Flex IAT ignition pull multiplier: 1.0x (128) at E0 -> 0.5x (64) at E100.
    cal.flex.weights[WEIGHT_IGN_TEMP_FAC] = [128, 118, 108, 99, 89, 80, 70, 64];

    let stock_u16_put = [0xFFFFu16; 4];
    let stock_u16_other = [0xFFFEu16; 4];
    let stock_u8_sentinel = [0xFEu8; 4];
    let dummy_dist = [0u8; 4];

    // 1. E50 (`fac_afu_ratio = 64` -> Q7 weight = 64 = 0.5x on linear curves).
    MOCK_ETH_RATIO.with(|c| c.set(64));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.flex.ethanol_ratio, 64);
    assert_eq!(state.flex.weights[WEIGHT_PUT_SP], 64);
    assert_eq!(state.flex.weights[WEIGHT_IGN], 64);
    assert_eq!(state.flex.weights[WEIGHT_LAMBDA], 64);
    assert_eq!(state.flex.weights[WEIGHT_MPI], 64);
    // Midpoint between x=58 (y=99) and x=77 (y=89): 99 + (-10 * 6)/19 = 96.
    assert_eq!(state.flex.weights[WEIGHT_IGN_TEMP_FAC], 96);

    // Put_sp: 24,000 + (4,000 * 64 / 128) = 26,000.
    MOCK_STOCK_PUT_SP.with(|c| c.set(40_000));
    let out_put = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_u16_put.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_put, 26_000);
    assert_eq!(state.flex.last_put_sp_delta, 2_000);

    // Ignition: stock 100 + (16 * 64 / 128) = 108.
    MOCK_STOCK_U8_MAP.with(|c| c.set(100));
    let out_ign = unsafe {
        run_ign_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_u8_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_ign, 108);
    assert_eq!(state.flex.last_ign_adder, FLEX_IGN_ZERO_OFFSET + 8);

    // Lambda: stock 2048 + (-200 * 64 / 128) = 1948.
    MOCK_STOCK_U16_MAP.with(|c| c.set(2048));
    let out_lam = unsafe {
        run_lambda_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_u16_other.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_lam, 1948);
    assert_eq!(state.flex.last_lambda_delta, -100);

    // MPI split: stock 100 + 2 * (20 * 64 / 128) = 120.
    MOCK_STOCK_U8_MAP.with(|c| c.set(100));
    let out_mpi = unsafe {
        run_mpi_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_u8_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_mpi, 120);
    assert_eq!(state.flex.last_mpi_adder, FLEX_MPI_ZERO_OFFSET + 10);

    // Ign temp pos fac: stock 128 * 96 / 128 = 96.
    MOCK_STOCK_U8_MAP.with(|c| c.set(128));
    let out_itf = unsafe {
        run_ign_temp_fac_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_u8_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            stock_u16_other.as_ptr(),
            0,
            0,
        )
    };
    assert_eq!(out_itf, 96);
    assert_eq!(state.flex.last_ign_temp_fac, 96);

    // 2. Switch to Map 1 (flex disabled): all channels pass stock values through unchanged.
    state.active_map = 1;
    MOCK_STOCK_U8_MAP.with(|c| c.set(100));
    assert_eq!(
        unsafe {
            run_ign_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                stock_u8_sentinel.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        },
        100
    );
    assert_eq!(state.flex.last_ign_adder, FLEX_IGN_ZERO_OFFSET);

    MOCK_STOCK_U16_MAP.with(|c| c.set(2048));
    assert_eq!(
        unsafe {
            run_lambda_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                stock_u16_other.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        },
        2048
    );
    assert_eq!(state.flex.last_lambda_delta, 0);

    MOCK_STOCK_U8_MAP.with(|c| c.set(128));
    assert_eq!(
        unsafe {
            run_ign_temp_fac_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                stock_u8_sentinel.as_ptr(),
                dummy_dist.as_ptr(),
                stock_u16_other.as_ptr(),
                0,
                0,
            )
        },
        128
    );
}

#[test]
fn flex_fuel_adders_saturate_cleanly_on_extreme_positive_and_negative_values() {
    let mut cal = MultiMapCal::default_cal();
    let mut state = MultiMapState::zeroed();
    cal.flex.map_enables[0] = FlexMapEnables::all_enabled();

    // Set ethanol = E100 (weight = 128 = 1.0x).
    unsafe { update_flex_weights(&raw mut state, &raw const cal, 128) };

    // Ignition saturation at 0 and 255.
    assert_eq!(
        unsafe { apply_flex_ign(&raw mut state, 250, 255, true) },
        255
    );
    assert_eq!(unsafe { apply_flex_ign(&raw mut state, 10, 0, true) }, 0);

    // Lambda saturation at 0 and 65535.
    assert_eq!(
        unsafe { apply_flex_lambda(&raw mut state, 60_000, 65_535, true) },
        65_535
    );
    assert_eq!(
        unsafe { apply_flex_lambda(&raw mut state, 1_000, 0, true) },
        0
    );

    // MPI saturation at 0 and 255.
    assert_eq!(
        unsafe { apply_flex_mpi(&raw mut state, 200, 255, true) },
        255
    );
    assert_eq!(unsafe { apply_flex_mpi(&raw mut state, 20, 0, true) }, 0);
}

#[test]
fn resume_trigger_and_degenerate_cal_bounds_never_panic_or_overflow() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.map_count = 0;
    cal.default_map = 250;
    cal.switch_trigger = TRIGGER_CRUISE_RESUME;
    cal.debounce_ticks = 0;
    cal.enter_hold_ticks = 0;
    cal.menu_timeout_ticks = 0;
    cal.tach_step_raw = 60_000;

    let mut state = MultiMapState::zeroed();

    unsafe {
        run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, core::ptr::null());
        run_nvm_store::<MockEcu>(&raw mut state, &raw const cal, core::ptr::null_mut());
    }
    assert_eq!(state.active_map, 0);

    cal.map_count = 99;
    MOCK_CRUISE_RESU.with(|c| c.set(true));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.menu_ticks, 1);

    MOCK_CRUISE_RESU.with(|c| c.set(false));
    MOCK_CRUISE_UP.with(|c| c.set(true));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.pending_map, 1);
    unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_TACH_OUT.with(Cell::get), u16::MAX);
}

// Rolling Antilag (RAL) tests

fn ral_ready_inputs() -> RalInputs {
    RalInputs {
        cruise_set: true,
        cruise_resu: false,
        menu_active: false,
        rpm_n: 3500,
        speed_kph: 80,
        gear: 3,
        pedal_pv_av_h: 922, // 90%
        oil_temp: 130,      // 90 degC
        coolant_temp: 184,  // 90 degC
        egt_tur_up: 31_141, // 700 degC
        brake_pressed: false,
        clutch_pressed: false,
        is_manual_trans: false,
        tqi_bas: 7040, // 220 Nm
    }
}

#[test]
fn ral_disabled_by_default_and_respects_per_map_enable_and_safety_interlocks() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    let mut state = MultiMapState::zeroed();

    // Default cal has all map_enables = 0 -> must never activate.
    let (sup, gate) = unsafe { step_ral_state(&raw mut state, &raw const cal, ral_ready_inputs()) };
    assert!(!sup && !gate);
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);

    // Enable RAL on Map 2 (index 1) only; active map is Map 1 (index 0) -> still blocked.
    cal.ral.map_enables[1] = 1;
    let (sup, _) = unsafe { step_ral_state(&raw mut state, &raw const cal, ral_ready_inputs()) };
    assert!(!sup);
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);

    // Switch to Map 2 (index 1) and verify each interlock blocks activation.
    state.active_map = 1;
    type RalBlocker = (&'static str, fn(&mut RalInputs));
    let blockers: [RalBlocker; 11] = [
        ("menu open", |i| i.menu_active = true),
        ("brake pressed", |i| i.brake_pressed = true),
        ("MT clutch pressed", |i| {
            i.is_manual_trans = true;
            i.clutch_pressed = true;
        }),
        ("neutral gear 0", |i| i.gear = 0),
        ("pedal below enter", |i| i.pedal_pv_av_h = 700),
        ("speed too low", |i| i.speed_kph = 15),
        ("speed too high", |i| i.speed_kph = 200),
        ("RPM too low", |i| i.rpm_n = 2500),
        ("RPM too high", |i| i.rpm_n = 5500),
        ("oil cold", |i| i.oil_temp = 90),
        ("coolant cold", |i| i.coolant_temp = 150),
    ];
    for (label, mutate) in blockers {
        let mut inp = ral_ready_inputs();
        mutate(&mut inp);
        state.ral.button_lockout = 0;
        let (sup, gate) = unsafe { step_ral_state(&raw mut state, &raw const cal, inp) };
        assert!(
            !sup && !gate && state.ral.phase == RAL_PHASE_IDLE,
            "interlock '{label}' failed to block RAL entry"
        );
    }

    // EGT already at/above abort limit blocks entry too.
    let mut hot = ral_ready_inputs();
    hot.egt_tur_up = cal.ral.max_egt_abort;
    state.ral.button_lockout = 0;
    unsafe { step_ral_state(&raw mut state, &raw const cal, hot) };
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);

    // On DSG (is_manual_trans == false), a floating clutch_pressed == true should not block RAL.
    let mut dsg_inp = ral_ready_inputs();
    dsg_inp.is_manual_trans = false;
    dsg_inp.clutch_pressed = true;
    state.ral.button_lockout = 0;
    let (sup, gate) = unsafe { step_ral_state(&raw mut state, &raw const cal, dsg_inp) };
    assert!(sup && gate && state.ral.phase == RAL_PHASE_ACTIVE);
}

#[test]
fn ral_post_map_confirm_set_lockout_prevents_accidental_activation() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.debounce_ticks = 1;
    cal.enter_hold_ticks = 2;
    cal.ral.map_enables = [1; NUM_MAPS];

    let mut state = MultiMapState::zeroed();
    MOCK_RPM.with(|c| c.set(3500));
    MOCK_SPEED_KPH.with(|c| c.set(80));
    MOCK_PEDAL_PV_AV_H.with(|c| c.set(950));
    MOCK_GEAR.with(|c| c.set(3));

    // Open map menu by holding Cancel for 2 ticks.
    MOCK_CRUISE_OFF.with(|c| c.set(true));
    unsafe {
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert!(state.menu_ticks > 0);
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);

    // Release Cancel and press SET to confirm map while at WOT; should confirm map, not enter RAL.
    MOCK_CRUISE_OFF.with(|c| c.set(false));
    MOCK_CRUISE_SET.with(|c| c.set(true));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.menu_ticks, 0);
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);
    assert_eq!(state.ral.button_lockout, 1);

    // Holding SET on subsequent ticks stays locked out.
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);

    // Release SET to clear lockout; next press enters RAL.
    MOCK_CRUISE_SET.with(|c| c.set(false));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.button_lockout, 0);

    MOCK_CRUISE_SET.with(|c| c.set(true));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.phase, RAL_PHASE_ACTIVE);
    // WOT gate must be cleared immediately on the activation tick.
    assert_eq!(MOCK_WOT_GATE_ENA.with(Cell::get), 0);
}

#[test]
fn ral_mooned_torque_max_boost_tune_bumpless_entry_pi_slew_wot_gate_and_crisp_release() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.ral.map_enables[0] = 1;
    let mut state = MultiMapState::zeroed();

    // Simulate a typical max-boost / mooned-torque tune:
    // stock tqi_sp_slow = 950 Nm (30400 raw), physical cylinder torque tqi_bas = 340 Nm (10880 raw).
    MOCK_RPM.with(|c| c.set(3500));
    MOCK_STOCK_TQI_SLOW.with(|c| c.set(30_400));
    MOCK_TQI_BAS.with(|c| c.set(10_880));

    // Seed last_stock_tqi_slow before RAL activates; stock thr_post keeps WOT gate = 1.
    unsafe {
        run_ral_tqsp::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_thr_post::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(MOCK_TQI_SP_SLOW.with(Cell::get), 30_400);
    assert_eq!(MOCK_WOT_GATE_ENA.with(Cell::get), 1);

    // Press SET at WOT: cap starts from physical tqi_bas (340 Nm), not 950 Nm.
    MOCK_CRUISE_SET.with(|c| c.set(true));
    unsafe {
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_tqsp::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_thr_post::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(state.ral.phase, RAL_PHASE_ACTIVE);
    assert_eq!(state.ral.target_rpm, 3500);
    assert_eq!(state.ral.tqi_slow_cap, 10_880); // 340 Nm bumpless
    assert_eq!(MOCK_TQI_SP_SLOW.with(Cell::get), 10_880);
    assert_eq!(MOCK_WOT_GATE_ENA.with(Cell::get), 0); // WOT forced-open gate disabled
    // Stock cruise task must be suppressed while RAL is active.
    assert_eq!(MOCK_CRUISE_CALLS.with(Cell::get), 0);

    // RPM creeps +200 RPM above target: slow PI pulls tqi_slow_cap down, limited by
    // tqi_slew_down (350 Nm/s = 112 raw/tick) so DV doesn't pop.
    MOCK_RPM.with(|c| c.set(3700));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.tqi_slow_cap, 10_880 - 112);

    // Sustained +200 RPM error walks smoothly down to min_tqi_slow (120 Nm = 3840).
    for _ in 0..100 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.ral.tqi_slow_cap, cal.ral.min_tqi_slow);
    // Conditional-integration anti-windup freezes tqi_i_acc once saturated at min_tqi_slow.
    let frozen_i = state.ral.tqi_i_acc;
    for _ in 0..40 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.ral.tqi_slow_cap, cal.ral.min_tqi_slow);
    assert_eq!(state.ral.tqi_i_acc, frozen_i);

    // Sudden pedal lift while clamped: stock_tqi_sp_slow drops to 0, run_ral_tqsp must not raise it.
    MOCK_STOCK_TQI_SLOW.with(|c| c.set(0));
    unsafe { run_ral_tqsp::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_TQI_SP_SLOW.with(Cell::get), 0);

    // Restore mooned WOT stock torque and release SET: throttle unlocks in ~50 ms.
    MOCK_STOCK_TQI_SLOW.with(|c| c.set(30_400));
    MOCK_RPM.with(|c| c.set(3500));
    MOCK_CRUISE_SET.with(|c| c.set(false));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.phase, RAL_PHASE_RAMP_OUT);

    // Release slew 8000 Nm/s = 2560 raw/tick: 3840 -> 14400 takes 5 ticks (50 ms) even with 950 Nm moon.
    for _ in 0..5 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.ral.thr_cap_active, 0);
    unsafe {
        run_ral_tqsp::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_thr_post::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(MOCK_TQI_SP_SLOW.with(Cell::get), 30_400); // Full mooned WOT restored
    assert_eq!(MOCK_WOT_GATE_ENA.with(Cell::get), 1); // WOT gate restored

    // Finish ignition/boost ramp-out (10 ticks total) -> returns to IDLE and stock cruise resumes.
    for _ in 0..8 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);
    assert!(MOCK_CRUISE_CALLS.with(Cell::get) > 0);
}

#[test]
fn ral_crank_sync_ignition_egt_curve_fast_trim_boost_override_and_lambda_ceiling() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.ral.map_enables[0] = 1;
    cal.ral.ramp_in_ticks = 1; // Instant full blend (weight = 255) for exact math checks
    cal.ral.ramp_out_ticks = 2;

    // Set Map 1 boost ceiling to 2000 hPa (24120 raw) at 3500 RPM to test ceiling clamping.
    for g in 0..PUT_SP_Y_LEN {
        for r in 0..PUT_SP_X_LEN {
            cal.put_sp_maps[0][g][r] = 24_120; // 2000 hPa ceiling on Map 1
            cal.put_sp_maps[1][g][r] = 36_180; // 3000 hPa ceiling on Map 2
        }
    }
    cal.ral.map_enables[1] = 1;

    let mut state = MultiMapState::zeroed();
    MOCK_RPM.with(|c| c.set(3500));
    MOCK_EGT_TUR_UP.with(|c| c.set(31_141)); // 700 degC -> base_ign = 47 (-18.0 degBTDC)
    MOCK_STOCK_IGA_AV.with(|c| c.set([127, 127, 127, 127])); // +12.0 degBTDC
    MOCK_CRUISE_SET.with(|c| c.set(true));

    // Activate on Map 1.
    unsafe {
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_iga::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(state.ral.ramp_weight, 255);
    assert_eq!(state.ral.base_ign_raw, 47);
    assert_eq!(MOCK_IGA_AV.with(Cell::get), [47, 47, 47, 47]);

    // Fast crank-sync RPM trim: RPM climbs +100 RPM above 3500 target (err = -100)
    // trim = (-100 * 8 * 8) / 300 = -21 raw -> 47 - 21 = 26, floored by ign_min_floor (28).
    MOCK_RPM.with(|c| c.set(3600));
    unsafe { run_ral_iga::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_IGA_AV.with(Cell::get), [28, 28, 28, 28]);

    // RPM dips -50 RPM below 3500 target (err = +50) -> trim = (50 * 8 * 8) / 300 = +10 -> 47 + 10 = 57.
    MOCK_RPM.with(|c| c.set(3450));
    unsafe { run_ral_iga::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_IGA_AV.with(Cell::get), [57, 57, 57, 57]);

    // Retard-only: if stock_iga_av is already more retarded (e.g. 40), don't advance.
    MOCK_STOCK_IGA_AV.with(|c| c.set([40, 40, 40, 40]));
    unsafe { run_ral_iga::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_IGA_AV.with(Cell::get), [40, 40, 40, 40]);

    // EGT climbs to 950 degC (39141 raw) -> base_ign backs off to 79 (-6.0 degBTDC).
    MOCK_STOCK_IGA_AV.with(|c| c.set([127, 127, 127, 127]));
    MOCK_RPM.with(|c| c.set(3500));
    MOCK_EGT_TUR_UP.with(|c| c.set(39_141));
    unsafe {
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_iga::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(state.ral.base_ign_raw, 79);
    assert_eq!(MOCK_IGA_AV.with(Cell::get), [79, 79, 79, 79]);

    // Boost pre-spool on Map 1 (2000 hPa ceiling): stock part-load put_sp = 1200 hPa (14472 raw),
    // RAL target at 3500 RPM is 2150 hPa (25929), capped to Map 1's 2000 hPa (24120).
    let put_sentinel = [0xFFFFu16];
    let dummy_dist = [0u8; 4];
    MOCK_STOCK_PUT_SP.with(|c| c.set(14_472));
    let out_m1 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            put_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_m1, 24_120);

    // On Map 2 (3000 hPa ceiling), RAL hits full 2150 hPa (25929 raw).
    state.active_map = 1;
    let out_m2 = unsafe {
        run_put_sp_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            put_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_m2, 25_929);

    // Lambda ceiling (0.800 = 819 raw): enriches 1.000 (1024) down to 819, leaves 0.750 (768) alone.
    let lam_sentinel = [0xFFFEu16];
    MOCK_STOCK_U16_MAP.with(|c| c.set(1024));
    let lam_enriched = unsafe {
        run_lambda_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            lam_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(lam_enriched, 819);

    MOCK_STOCK_U16_MAP.with(|c| c.set(768));
    let lam_already_rich = unsafe {
        run_lambda_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            lam_sentinel.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(lam_already_rich, 768);
}

#[test]
fn ral_timeout_egt_abort_cooldown_misfire_tail_and_mil_blink() {
    reset_mocks();
    let mut cal = MultiMapCal::default_cal();
    cal.ral.map_enables[0] = 1;
    cal.ral.max_duration_ticks = 25;
    cal.ral.cooldown_ticks = 10;
    cal.ral.ramp_in_ticks = 1;
    cal.ral.ramp_out_ticks = 1;
    cal.ral.tqi_release_slew = 0; // Instant throttle release
    cal.ral.mis_tail_ticks = 5;

    let mut state = MultiMapState::zeroed();
    MOCK_RPM.with(|c| c.set(3500));
    MOCK_CRUISE_SET.with(|c| c.set(true));

    // Tick 1: enters Active, MIL blink starts ON, misfire inhibit active.
    unsafe {
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_mil::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_mis_inh::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(state.ral.phase, RAL_PHASE_ACTIVE);
    assert_eq!(MOCK_MIL_LAMP.with(Cell::get), 1);
    assert_eq!(MOCK_MIS_INH.with(Cell::get), 1);

    // After RAL_MIL_BLINK_HALF_PERIOD_TICKS (20) ticks, MIL phase toggles to 0.
    for _ in 0..RAL_MIL_BLINK_HALF_PERIOD_TICKS {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    unsafe { run_ral_mil::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_MIL_LAMP.with(Cell::get), 0);

    // Run until max_duration_ticks (25) triggers timeout -> RampOut -> Cooldown.
    for _ in 0..6 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.ral.phase, RAL_PHASE_RAMP_OUT);
    assert_eq!(state.ral.abort_reason, RAL_EXIT_TIMEOUT);
    assert_eq!(state.ral.button_lockout, 1);

    // Next tick finishes RampOut -> Cooldown; stock MIL restores 0; misfire tail stays active.
    unsafe {
        run_cruise_task::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_mil::<MockEcu>(&raw mut state, &raw const cal);
        run_ral_mis_inh::<MockEcu>(&raw mut state, &raw const cal);
    }
    assert_eq!(state.ral.phase, RAL_PHASE_COOLDOWN);
    assert_eq!(MOCK_MIL_LAMP.with(Cell::get), 0);
    assert_eq!(MOCK_MIS_INH.with(Cell::get), 1);

    // Misfire tail (5 ticks) expires cleanly while in Cooldown.
    for _ in 0..6 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    unsafe { run_ral_mis_inh::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(MOCK_MIS_INH.with(Cell::get), 0);

    // Finish Cooldown while holding SET -> Idle, but button_lockout prevents re-trigger.
    for _ in 0..6 {
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    }
    assert_eq!(state.ral.phase, RAL_PHASE_IDLE);
    assert_eq!(state.ral.button_lockout, 1);

    // Release SET, re-press SET -> Active; trigger EGT hard abort.
    MOCK_CRUISE_SET.with(|c| c.set(false));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    MOCK_CRUISE_SET.with(|c| c.set(true));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.phase, RAL_PHASE_ACTIVE);

    MOCK_EGT_TUR_UP.with(|c| c.set(cal.ral.max_egt_abort));
    unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
    assert_eq!(state.ral.phase, RAL_PHASE_RAMP_OUT);
    assert_eq!(state.ral.abort_reason, RAL_EXIT_EGT);
    assert_eq!(state.ral.cooldown_ticks, cal.ral.cooldown_ticks);
}

#[test]
fn proof_nvm_load_sanitizes_all_65536_raw_values() {
    let mut cal = MultiMapCal::default_cal();
    for map_count in [1u8, 3, NUM_MAPS as u8] {
        cal.map_count = map_count;
        cal.default_map = 0;
        let mut nvm_block = [0u16; 52];
        for raw in 0u16..=u16::MAX {
            nvm_block[NVM_SLOT_U16_INDEX] = raw;
            let mut state = MultiMapState::zeroed();
            unsafe { nvm_load_state(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
            assert_eq!(state.magic, STATE_MAGIC);
            assert!(
                state.active_map < map_count,
                "raw=0x{raw:04X}, active_map={}, map_count={map_count}",
                state.active_map
            );
            assert!(
                state.pending_map < map_count,
                "raw=0x{raw:04X}, pending_map={}, map_count={map_count}",
                state.pending_map
            );
        }
    }
}

#[test]
fn proof_ral_every_safety_interlock_dominates() {
    let mut cal = MultiMapCal::default_cal();
    cal.ral.map_enables = [1; NUM_MAPS];

    type RalAbort = (
        &'static str,
        fn(&mut RalInputs, &mut MultiMapState, &mut MultiMapCal),
    );
    let aborts: [RalAbort; 11] = [
        ("brake active", |i, _, _| i.brake_pressed = true),
        ("MT clutch active", |i, _, _| {
            i.is_manual_trans = true;
            i.clutch_pressed = true;
        }),
        ("pedal below hold", |i, _, c| {
            i.pedal_pv_av_h = c.ral.min_pedal_hold.saturating_sub(1);
        }),
        ("speed below min", |i, _, c| {
            i.speed_kph = c.ral.min_speed_kph.saturating_sub(1);
        }),
        ("speed above max", |i, _, c| {
            i.speed_kph = c.ral.max_speed_kph.saturating_add(1);
        }),
        ("overspeed abort", |i, s, c| {
            i.rpm_n = s
                .ral
                .target_rpm
                .saturating_add(c.ral.overspeed_abort_rpm)
                .saturating_add(1);
        }),
        ("EGT abort", |i, _, c| i.egt_tur_up = c.ral.max_egt_abort),
        ("duration timeout", |_, s, c| {
            s.ral.active_ticks = c.ral.max_duration_ticks;
        }),
        ("map menu open", |i, _, _| i.menu_active = true),
        ("gear neutral", |i, _, _| i.gear = 0),
        ("map RAL disabled", |_, _, c| c.ral.map_enables[0] = 0),
    ];

    for (label, inject) in aborts {
        let mut c = cal;
        let mut s = MultiMapState::zeroed();
        let ready = ral_ready_inputs();
        let (sup, gate) = unsafe { step_ral_state(&raw mut s, &raw const c, ready) };
        assert!(sup && gate && s.ral.phase == RAL_PHASE_ACTIVE);

        let mut fault_inp = ready;
        inject(&mut fault_inp, &mut s, &mut c);
        unsafe { step_ral_state(&raw mut s, &raw const c, fault_inp) };
        assert_ne!(
            s.ral.phase, RAL_PHASE_ACTIVE,
            "safety interlock '{label}' failed to exit RAL_PHASE_ACTIVE"
        );
    }
}

#[test]
fn proof_ral_fail_safe_bounds() {
    let mut cal = MultiMapCal::default_cal();
    cal.ral.map_enables = [1; NUM_MAPS];
    cal.ral.lambda_ceiling = 819;
    let mut state = MultiMapState::zeroed();
    state.ral.phase = RAL_PHASE_ACTIVE;
    state.ral.ramp_weight = 255;

    let samples = [0u16, 1, 512, 819, 1024, 15_000, 30_000, 48_241, 65_535];
    for normal in samples {
        for map_ceil in samples {
            let put_out =
                unsafe { apply_ral_put_sp(&raw mut state, &raw const cal, normal, map_ceil, 3500) };
            assert!(put_out <= map_ceil);
        }
        let lam_out = unsafe { apply_ral_lambda(&raw mut state, &raw const cal, normal) };
        assert!(lam_out <= normal);
    }

    for stock in 0u8..=u8::MAX {
        for target in 0u8..=u8::MAX {
            for w in [0u8, 1, 64, 128, 192, 255] {
                assert!(blend_ign_retard_q8(stock, target, w) <= stock);
            }
        }
    }
}

#[test]
fn proof_flex_neutral_or_disabled_is_exact_identity() {
    let mut state = MultiMapState::zeroed();
    for w in [0u8, 1, 64, 128, 255] {
        state.flex.weights = [w; FLEX_NUM_WEIGHTS];
        for stock in 0u8..=u8::MAX {
            assert_eq!(
                unsafe { apply_flex_ign(&raw mut state, stock, 0, false) },
                stock
            );
            assert_eq!(
                unsafe { apply_flex_ign(&raw mut state, stock, FLEX_IGN_ZERO_OFFSET, true) },
                stock
            );
            assert_eq!(
                unsafe { apply_flex_mpi(&raw mut state, stock, 0, false) },
                stock
            );
            assert_eq!(
                unsafe { apply_flex_mpi(&raw mut state, stock, FLEX_MPI_ZERO_OFFSET, true) },
                stock
            );
            assert_eq!(
                unsafe { apply_flex_ign_temp_fac(&raw mut state, stock, false) },
                stock
            );
        }
        for stock in [0u16, 1, 512, 1024, 32_767, 32_768, 48_241, 65_535] {
            assert_eq!(
                unsafe { apply_flex_lambda(&raw mut state, stock, 0, false) },
                stock
            );
            assert_eq!(
                unsafe { apply_flex_lambda(&raw mut state, stock, FLEX_U16_ZERO_OFFSET, true) },
                stock
            );
        }
    }

    state.flex.weights[WEIGHT_IGN_TEMP_FAC] = FLEX_WEIGHT_UNITY;
    for stock in 0u8..=u8::MAX {
        assert_eq!(
            unsafe { apply_flex_ign_temp_fac(&raw mut state, stock, true) },
            stock
        );
    }
}
