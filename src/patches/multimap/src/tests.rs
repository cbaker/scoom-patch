use crate::*;
use core::mem::{offset_of, size_of};
use simos18::signals::{
    AxisLookupAsw, EngineSignals, FlexFuelAsw, FlexFuelSignals, Map2dLookupAsw, MultiMapAsw,
    MultiMapSignals, RoRamVar, RwRamVar,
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
        // When passed a non-null flex table (e.g., lambda_adder / torque_adder), read element 0
        // unless it's the dummy stock map (sentinel 0xFFFF in tests).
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
}

#[test]
fn binary_layout_of_cal_and_state_is_packed_and_xdf_stable() {
    assert_eq!(size_of::<FlexMapEnables>(), 6);
    assert_eq!(size_of::<FlexFuelCal>(), 1086);
    assert_eq!(size_of::<MultiMapCal>(), 2096);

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

    assert_eq!(offset_of!(FlexFuelCal, put_sp_adder), 0x000);
    assert_eq!(offset_of!(FlexFuelCal, lambda_adder), 0x0C0);
    assert_eq!(offset_of!(FlexFuelCal, torque_adder), 0x180);
    assert_eq!(offset_of!(FlexFuelCal, ign_adder), 0x298);
    assert_eq!(offset_of!(FlexFuelCal, mpi_adder), 0x398);
    assert_eq!(offset_of!(FlexFuelCal, eth_axis), 0x3E8);
    assert_eq!(offset_of!(FlexFuelCal, weights), 0x3F0);
    assert_eq!(offset_of!(FlexFuelCal, map_enables), 0x420);

    assert_eq!(size_of::<FlexFuelState>(), 16);
    assert_eq!(size_of::<MultiMapState>(), 32);
    assert_eq!(offset_of!(MultiMapState, magic), 0x00);
    assert_eq!(offset_of!(MultiMapState, active_map), 0x04);
    assert_eq!(offset_of!(MultiMapState, pending_map), 0x05);
    assert_eq!(offset_of!(MultiMapState, menu_ticks), 0x0C);
    assert_eq!(offset_of!(MultiMapState, last_map_put_sp), 0x0E);
    assert_eq!(offset_of!(MultiMapState, flex), 0x10);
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

    assert_eq!(<A05 as MultiMapSignals>::ACTUAL_GEAR.addr(), 0xD001_62F7);
    assert_eq!(<A05 as MultiMapSignals>::CRUISE_OFF.addr(), 0xD001_5DA0);
    assert_eq!(<A05 as MultiMapSignals>::CRUISE_UP.addr(), 0xD001_5DA3);
    assert_eq!(<A05 as MultiMapSignals>::CRUISE_DOWN.addr(), 0xD001_5D9E);
    assert_eq!(<A05 as MultiMapSignals>::TACH_DISPLAY_N.addr(), 0xD001_A0C8);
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
            last_put_sp_delta: -999,
            last_lambda_delta: 888,
            last_torque_delta: 777,
        },
    };

    let mut nvm_block = [0u16; 52];
    unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
    assert_eq!(state.magic, STATE_MAGIC);
    assert_eq!(state.active_map, 1);
    assert_eq!(state.menu_ticks, 0);
    assert_eq!(state.flex.weights[WEIGHT_IGN_TEMP_FAC], FLEX_WEIGHT_UNITY);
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

    // Flex max torque adder = +1000 raw (unsigned).
    cal.flex.torque_adder = [1000; FLEX_TORQUE_LEN];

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
    assert_eq!(state.flex.weights[WEIGHT_TORQUE], 64);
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

    // Torque max: stock 12000 + (1000 * 64 / 128) = 12500.
    MOCK_STOCK_U16_MAP.with(|c| c.set(12_000));
    let out_tq = unsafe {
        run_torque_lookup::<MockEcu>(
            &raw mut state,
            &raw const cal,
            stock_u16_other.as_ptr(),
            dummy_dist.as_ptr(),
            dummy_dist.as_ptr(),
        )
    };
    assert_eq!(out_tq, 12_500);
    assert_eq!(state.flex.last_torque_delta, 500);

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

    // 2. Switch to Map 1 (flex disabled) -> all channels pass stock values unmodified!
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

    // Torque saturation at 65535.
    assert_eq!(
        unsafe { apply_flex_torque(&raw mut state, 60_000, 20_000, true) },
        65_535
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
