//! Multi-Map (`multimap`) switching and per-map `(N x gear)` `put_sp` boost setpoint patch
//! for Continental Simos 18 / 18.10.
//!
//! ## Scope
//! 1. **Map Switching (5 switchable slots, persisted in NVM)**:
//!    - Driver enters the map-select menu by holding the configured trigger for
//!      `enter_hold_ticks` (default 2.0 s / 200 ticks at 10 ms):
//!      - `0` (default): Cruise `CANCEL` / `OFF` (`lv_can_crus_off`)
//!      - `1`: Cruise `RESUME` (`lv_can_crus_resu`)
//!      - `2`: Engine off (`n == 0`) + accelerator pedal `pv_av_h >= pedal_enter_thd`
//!    - While the menu is active (`menu_ticks > 0`):
//!      - Dashboard tachometer (`NDispOptm_n_VW`) displays `(pending_map + 1) * 1000 RPM`
//!        (`1000..=5000 RPM` for Maps `1..=5`).
//!      - Cruise `+` (`lv_can_crus_up`) increments `pending_map` (in engine-off pedal mode,
//!        tapping the brake `lv_bls` cycles `1 -> 2 -> ... -> N -> 1`).
//!      - Cruise `-` (`lv_can_crus_down`) decrements `pending_map`.
//!      - Cruise `SET` (`lv_can_crus_set`) immediately confirms `pending_map`, or releasing
//!        controls for `menu_timeout_ticks` (default 3.0 s) auto-commits `pending_map`.
//!      - Stock cruise-control input handling is suppressed while selecting a map unless
//!        cruise speed regulation is already active (`VLCSt_st_VW == 2 && lv_can_crus_main`).
//!    - Active map is persisted across ignition cycles in spare halfword `+40` of the
//!      stock 104-byte NVM block (`0x8005F980..0x8005F98C`) tagged with `0xA500`.
//!
//! 2. **Per-Map `put_sp` Boost Setpoint (`X = N` engine speed, `Y = gear`)**:
//!    - Hooks the `ip_put_sp(n, prs_im_sp)` lookup callsite (`0x80190178` on `SC800S50`).
//!    - Evaluates the active map's `8 x 12` `put_sp` table (`Y = gear [0..=7]`,
//!      `X = N [2000..=7500 RPM]`, `12.060177 LSB/hPa`) and returns
//!      `min(stock_ip_put_sp, map_put_sp)` so part-throttle pedal modulation, transient
//!      filtering (`put_sp_fil`), and turbo protection limits remain 100% stock.

#![cfg_attr(target_os = "none", no_std)]

use core::cell::UnsafeCell;
use core::ptr::{read_volatile, write_volatile};
use simos18::cal::lookup_2d_u16_volatile;
use simos18::signals::{EngineSignals, Map2dLookupAsw, MultiMapAsw, MultiMapSignals};
#[cfg(feature = "target-s50")]
use simos18::targets::ActiveTarget;

/// Maximum number of calibration map slots compiled into `CAL_CAVE` (Maps 1..=5).
pub const NUM_MAPS: usize = 5;
/// Number of engine-speed (`N`, RPM) X-axis breakpoints for `put_sp`.
pub const PUT_SP_X_LEN: usize = 12;
/// Number of gear (`0..=7`) Y-axis breakpoints for `put_sp`.
pub const PUT_SP_Y_LEN: usize = 8;

/// Default non-limiting `put_sp` ceiling (`4000.0 hPa` * `12.060177 LSB/hPa` = `48241`).
pub const PUT_SP_DEFAULT_4000_HPA_RAW: u16 = 48_241;
/// Default MQB tachometer step per map slot (`NDispOptm_n_VW`, `0.25 RPM/LSB` + gauge offset ≈ 1000 RPM).
pub const DEFAULT_TACH_STEP_RAW: u16 = 4_064;

/// Magic word guarding uninitialized `(NOLOAD)` DSPR `.patch_ram` on cold boot (`"SCMM"`).
pub const STATE_MAGIC: u32 = 0x5343_4D4D;

/// `u16` index (`+40` bytes) inside the stock 104-byte NVM block (`0..=39` bytes used by stock).
pub const NVM_SLOT_U16_INDEX: usize = 20;
/// Upper-byte validity tag written alongside `active_map` in NVM (`0xA500 | slot`).
pub const NVM_TAG_MASK: u16 = 0xFF00;
pub const NVM_TAG_VALUE: u16 = 0xA500;

/// Sentinel stored in button debounce counters once an edge has fired, cleared on button release.
const DEBOUNCE_LATCHED: u8 = 0xFF;

/// Cruise control state `VLCSt_st_VW == 2` (active vehicle speed regulation).
const VLC_STATE_ACTIVE_CONTROL: u8 = 2;

/// Menu entry trigger selection (`MultiMapCal::switch_trigger`).
pub const TRIGGER_CRUISE_CANCEL: u8 = 0;
pub const TRIGGER_CRUISE_RESUME: u8 = 1;
pub const TRIGGER_ENGINE_OFF_PEDAL: u8 = 2;

/// Flash-resident (`CAL_CAVE`) calibration block for `multimap` (`1012` bytes, zero padding).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiMapCal {
    /// Number of enabled maps (`1..=5`, default `5`).
    pub map_count: u8,
    /// Fallback/initial map index (`0..map_count - 1`, default `0` = Map 1).
    pub default_map: u8,
    /// Menu entry trigger (`0` = Cruise Cancel, `1` = Cruise Resume, `2` = Engine-off WOT pedal).
    pub switch_trigger: u8,
    /// Button debounce threshold in 10 ms ticks (default `5` = 50 ms).
    pub debounce_ticks: u8,
    /// Entry hold duration in 10 ms ticks (default `200` = 2.0 s).
    pub enter_hold_ticks: u16,
    /// Menu auto-commit timeout in 10 ms ticks (default `300` = 3.0 s).
    pub menu_timeout_ticks: u16,
    /// Accelerator pedal (`pv_av_h`) threshold for `TRIGGER_ENGINE_OFF_PEDAL` (default `512`).
    pub pedal_enter_thd: u16,
    /// Cluster tachometer step per 1-based map slot (`NDispOptm_n_VW`, default `4064` ≈ 1000 RPM).
    pub tach_step_raw: u16,
    /// Shared 12-point X axis: engine speed `N` in RPM (`1.0 RPM/LSB`).
    pub put_sp_x_n_rpm: [u16; PUT_SP_X_LEN],
    /// Shared 8-point Y axis: actual `gear` (`0..=7`, `1.0 gear/LSB`).
    pub put_sp_y_gear: [u16; PUT_SP_Y_LEN],
    /// Per-map 2D `put_sp` setpoint tables (`[map][gear_y][rpm_x]`, `12.060177 LSB/hPa`).
    pub put_sp_maps: [[[u16; PUT_SP_X_LEN]; PUT_SP_Y_LEN]; NUM_MAPS],
}

impl MultiMapCal {
    pub const fn default_cal() -> Self {
        Self {
            map_count: NUM_MAPS as u8,
            default_map: 0,
            switch_trigger: TRIGGER_CRUISE_CANCEL,
            debounce_ticks: 5,
            enter_hold_ticks: 200,
            menu_timeout_ticks: 300,
            pedal_enter_thd: 512,
            tach_step_raw: DEFAULT_TACH_STEP_RAW,
            put_sp_x_n_rpm: [
                2000, 2500, 3000, 3500, 4000, 4500, 5000, 5500, 6000, 6500, 7000, 7500,
            ],
            put_sp_y_gear: [0, 1, 2, 3, 4, 5, 6, 7],
            put_sp_maps: [[[PUT_SP_DEFAULT_4000_HPA_RAW; PUT_SP_X_LEN]; PUT_SP_Y_LEN]; NUM_MAPS],
        }
    }
}

/// Uninitialized DSPR scratch-RAM state (`PATCH_RAM`, `16` bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiMapState {
    /// `STATE_MAGIC` (`0x5343_4D4D`) once initialized.
    pub magic: u32,
    /// Active map slot (`0..map_count - 1`).
    pub active_map: u8,
    /// Candidate map slot previewed on tachometer while `menu_ticks > 0`.
    pub pending_map: u8,
    /// Increment button debounce state (`DEBOUNCE_LATCHED` while waiting for release).
    pub up_debounce: u8,
    /// Decrement button debounce state.
    pub down_debounce: u8,
    /// Immediate-confirm (`SET`) button debounce state.
    pub set_debounce: u8,
    /// `1` while the entry trigger is still held immediately after opening the menu.
    pub entry_latched: u8,
    /// 10 ms tick counter while holding the entry trigger prior to menu activation.
    pub enter_hold_count: u16,
    /// Remaining 10 ms ticks before auto-committing `pending_map` (`0` = menu closed).
    pub menu_ticks: u16,
    /// Latest per-map `(N, gear)` `put_sp` target lookup result (diagnostic RAM observable).
    pub last_map_put_sp: u16,
}

impl MultiMapState {
    pub const fn zeroed() -> Self {
        Self {
            magic: 0,
            active_map: 0,
            pending_map: 0,
            up_debounce: 0,
            down_debounce: 0,
            set_debounce: 0,
            entry_latched: 0,
            enter_hold_count: 0,
            menu_ticks: 0,
            last_map_put_sp: 0,
        }
    }
}

/// Sync wrapper placing mutable patch state in `.patch_ram` without `static mut` references.
#[repr(transparent)]
pub struct StateCell(UnsafeCell<MultiMapState>);

unsafe impl Sync for StateCell {}

impl StateCell {
    pub const fn new(val: MultiMapState) -> Self {
        Self(UnsafeCell::new(val))
    }

    #[inline(always)]
    pub const fn get(&self) -> *mut MultiMapState {
        self.0.get()
    }
}

/// Exported `CAL_CAVE` calibration table block (`PFLASH1`).
#[cfg_attr(target_os = "none", unsafe(link_section = ".cal_cave"))]
#[unsafe(no_mangle)]
pub static MULTIMAP_CAL: MultiMapCal = MultiMapCal::default_cal();

/// Exported `PATCH_RAM` runtime state block (`DSPR`, `NOLOAD`).
#[cfg_attr(target_os = "none", unsafe(link_section = ".patch_ram"))]
#[unsafe(no_mangle)]
pub static MULTIMAP_STATE: StateCell = StateCell::new(MultiMapState::zeroed());

/// Snapshot of live driver inputs sampled on each 10 ms cruise task tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct SwitchInputs {
    pub rpm_n: u16,
    pub pedal_pv_av_h: u16,
    pub brake_bls: bool,
    pub cruise_off: bool,
    pub cruise_resu: bool,
    pub cruise_set: bool,
    pub cruise_up: bool,
    pub cruise_down: bool,
    pub cruise_main: bool,
    pub vlc_state: u8,
}

#[inline(always)]
unsafe fn read_effective_map_count(cal: *const MultiMapCal) -> u8 {
    let raw = unsafe { read_volatile(&raw const (*cal).map_count) };
    if raw == 0 {
        1
    } else if raw > NUM_MAPS as u8 {
        NUM_MAPS as u8
    } else {
        raw
    }
}

#[inline(always)]
const fn clamp_map_slot(slot: u8, map_count: u8) -> u8 {
    if slot >= map_count {
        map_count.saturating_sub(1)
    } else {
        slot
    }
}

#[inline(always)]
unsafe fn read_default_map(cal: *const MultiMapCal, map_count: u8) -> u8 {
    let raw = unsafe { read_volatile(&raw const (*cal).default_map) };
    clamp_map_slot(raw, map_count)
}

/// Initialize `state` deterministically if `.patch_ram` has not yet been initialized.
/// Always clamps `active_map` and `pending_map` to `< map_count`.
pub unsafe fn ensure_state_initialized(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) -> (u8, u8) {
    let map_count = unsafe { read_effective_map_count(cal) };
    let magic = unsafe { read_volatile(&raw const (*state).magic) };
    if magic != STATE_MAGIC {
        let def_map = unsafe { read_default_map(cal, map_count) };
        unsafe {
            write_volatile(&raw mut (*state).active_map, def_map);
            write_volatile(&raw mut (*state).pending_map, def_map);
            write_volatile(&raw mut (*state).up_debounce, 0);
            write_volatile(&raw mut (*state).down_debounce, 0);
            write_volatile(&raw mut (*state).set_debounce, 0);
            write_volatile(&raw mut (*state).entry_latched, 0);
            write_volatile(&raw mut (*state).enter_hold_count, 0);
            write_volatile(&raw mut (*state).menu_ticks, 0);
            write_volatile(&raw mut (*state).last_map_put_sp, 0);
            write_volatile(&raw mut (*state).magic, STATE_MAGIC);
        }
        return (def_map, map_count);
    }

    let cur = clamp_map_slot(
        unsafe { read_volatile(&raw const (*state).active_map) },
        map_count,
    );
    unsafe { write_volatile(&raw mut (*state).active_map, cur) };
    (cur, map_count)
}

/// Restore `active_map` from spare halfword `+40` of the stock 104-byte NVM block if valid,
/// falling back to `cal.default_map` on first boot or untagged NVM data.
pub unsafe fn nvm_load_state(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    nvm_buf: *const u16,
) {
    let map_count = unsafe { read_effective_map_count(cal) };
    let mut restored = unsafe { read_default_map(cal, map_count) };

    if !nvm_buf.is_null() {
        let raw = unsafe { read_volatile(nvm_buf.add(NVM_SLOT_U16_INDEX)) };
        if (raw & NVM_TAG_MASK) == NVM_TAG_VALUE {
            let saved_slot = (raw & 0x00FF) as u8;
            if saved_slot < map_count {
                restored = saved_slot;
            }
        }
    }

    unsafe {
        write_volatile(&raw mut (*state).active_map, restored);
        write_volatile(&raw mut (*state).pending_map, restored);
        write_volatile(&raw mut (*state).up_debounce, 0);
        write_volatile(&raw mut (*state).down_debounce, 0);
        write_volatile(&raw mut (*state).set_debounce, 0);
        write_volatile(&raw mut (*state).entry_latched, 0);
        write_volatile(&raw mut (*state).enter_hold_count, 0);
        write_volatile(&raw mut (*state).menu_ticks, 0);
        write_volatile(&raw mut (*state).last_map_put_sp, 0);
        write_volatile(&raw mut (*state).magic, STATE_MAGIC);
    }
}

/// Persist `active_map` into spare halfword `+40` of the stock 104-byte NVM block.
pub unsafe fn nvm_store_state(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    nvm_buf: *mut u16,
) {
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    if !nvm_buf.is_null() {
        let tagged = NVM_TAG_VALUE | (active_map as u16);
        unsafe { write_volatile(nvm_buf.add(NVM_SLOT_U16_INDEX), tagged) };
    }
}

/// Reset `MultiMapState` to `cal.default_map` when the ECU resets NVM defaults.
pub unsafe fn nvm_reset_state(state: *mut MultiMapState, cal: *const MultiMapCal) {
    unsafe { write_volatile(&raw mut (*state).magic, 0) };
    let _ = unsafe { ensure_state_initialized(state, cal) };
}

/// Edge-triggered button debouncer. Returns `true` exactly once per press after `threshold` ticks.
#[inline]
fn poll_debounced_edge(counter: &mut u8, pressed: bool, threshold: u8) -> bool {
    if !pressed {
        *counter = 0;
        return false;
    }
    if *counter == DEBOUNCE_LATCHED {
        return false;
    }
    let next = counter.saturating_add(1);
    if next >= threshold {
        *counter = DEBOUNCE_LATCHED;
        true
    } else {
        *counter = next;
        false
    }
}

/// Advance the 10 ms map-switching state machine by one tick.
///
/// Returns `true` if the stock cruise-control task should execute on this tick, or `false`
/// when stock cruise button processing should be suppressed while selecting a map.
pub unsafe fn step_switch_state(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    inp: SwitchInputs,
) -> bool {
    let (active_map, map_count) = unsafe { ensure_state_initialized(state, cal) };
    let trigger_mode = unsafe { read_volatile(&raw const (*cal).switch_trigger) };
    let debounce_thd = unsafe { read_volatile(&raw const (*cal).debounce_ticks) }.clamp(1, 250);
    let enter_hold_thd = unsafe { read_volatile(&raw const (*cal).enter_hold_ticks) }.max(1);
    let menu_timeout = unsafe { read_volatile(&raw const (*cal).menu_timeout_ticks) }.max(1);
    let pedal_thd = unsafe { read_volatile(&raw const (*cal).pedal_enter_thd) };

    let pedal_mode_ready = trigger_mode == TRIGGER_ENGINE_OFF_PEDAL && inp.rpm_n == 0;
    let entry_pressed = match trigger_mode {
        TRIGGER_CRUISE_RESUME => inp.cruise_resu,
        TRIGGER_ENGINE_OFF_PEDAL => pedal_mode_ready && inp.pedal_pv_av_h >= pedal_thd,
        _ => inp.cruise_off,
    };

    let mut menu_ticks = unsafe { read_volatile(&raw const (*state).menu_ticks) };
    let was_in_menu = menu_ticks > 0;

    if menu_ticks == 0 {
        // Menu closed: monitor entry hold trigger.
        let mut hold = unsafe { read_volatile(&raw const (*state).enter_hold_count) };
        if entry_pressed {
            hold = hold.saturating_add(1);
            if hold >= enter_hold_thd {
                let up_held = inp.cruise_up || (pedal_mode_ready && inp.brake_bls);
                unsafe {
                    write_volatile(&raw mut (*state).pending_map, active_map);
                    write_volatile(&raw mut (*state).menu_ticks, menu_timeout);
                    write_volatile(&raw mut (*state).entry_latched, 1);
                    write_volatile(&raw mut (*state).enter_hold_count, 0);
                    // Latch only buttons already held at entry so fresh presses respond on the next tick.
                    write_volatile(
                        &raw mut (*state).up_debounce,
                        if up_held { DEBOUNCE_LATCHED } else { 0 },
                    );
                    write_volatile(
                        &raw mut (*state).down_debounce,
                        if inp.cruise_down { DEBOUNCE_LATCHED } else { 0 },
                    );
                    write_volatile(
                        &raw mut (*state).set_debounce,
                        if inp.cruise_set { DEBOUNCE_LATCHED } else { 0 },
                    );
                }
                menu_ticks = menu_timeout;
            } else {
                unsafe { write_volatile(&raw mut (*state).enter_hold_count, hold) };
            }
        } else if hold != 0 {
            unsafe { write_volatile(&raw mut (*state).enter_hold_count, 0) };
        }
    } else {
        // Menu open: handle release of entry trigger, +/- navigation, SET confirm, and timeout.
        let mut entry_latched = unsafe { read_volatile(&raw const (*state).entry_latched) };
        if entry_latched != 0 {
            if entry_pressed {
                menu_ticks = menu_timeout;
            } else {
                entry_latched = 0;
                unsafe { write_volatile(&raw mut (*state).entry_latched, 0) };
            }
        }

        let mut pending = clamp_map_slot(
            unsafe { read_volatile(&raw const (*state).pending_map) },
            map_count,
        );
        let mut up_deb = unsafe { read_volatile(&raw const (*state).up_debounce) };
        let mut down_deb = unsafe { read_volatile(&raw const (*state).down_debounce) };
        let mut set_deb = unsafe { read_volatile(&raw const (*state).set_debounce) };

        let brake_step = pedal_mode_ready && inp.brake_bls;
        let up_pressed = inp.cruise_up || brake_step;
        let mut stepped = false;

        if poll_debounced_edge(&mut up_deb, up_pressed, debounce_thd) {
            if brake_step && !inp.cruise_up {
                // Single-pedal brake tap cycles 0 -> 1 -> ... -> map_count - 1 -> 0.
                pending = if pending + 1 < map_count {
                    pending + 1
                } else {
                    0
                };
            } else if pending + 1 < map_count {
                pending += 1;
            }
            menu_ticks = menu_timeout;
            stepped = true;
        }

        if poll_debounced_edge(&mut down_deb, inp.cruise_down, debounce_thd) {
            pending = pending.saturating_sub(1);
            menu_ticks = menu_timeout;
            stepped = true;
        }

        let confirmed = poll_debounced_edge(&mut set_deb, inp.cruise_set, debounce_thd);

        unsafe {
            write_volatile(&raw mut (*state).up_debounce, up_deb);
            write_volatile(&raw mut (*state).down_debounce, down_deb);
            write_volatile(&raw mut (*state).set_debounce, set_deb);
            write_volatile(&raw mut (*state).pending_map, pending);
        }

        if confirmed {
            unsafe {
                write_volatile(&raw mut (*state).active_map, pending);
                write_volatile(&raw mut (*state).menu_ticks, 0);
                write_volatile(&raw mut (*state).entry_latched, 0);
            }
            menu_ticks = 0;
        } else if !stepped && entry_latched == 0 {
            menu_ticks = menu_ticks.saturating_sub(1);
            if menu_ticks == 0 {
                unsafe { write_volatile(&raw mut (*state).active_map, pending) };
            }
            unsafe { write_volatile(&raw mut (*state).menu_ticks, menu_ticks) };
        } else {
            unsafe { write_volatile(&raw mut (*state).menu_ticks, menu_ticks) };
        }
    }

    if was_in_menu || menu_ticks > 0 {
        // Keep stock cruise alive only if vehicle speed control is already actively engaged.
        inp.vlc_state == VLC_STATE_ACTIVE_CONTROL && inp.cruise_main
    } else {
        true
    }
}

/// Compute tachometer override (`NDispOptm_n_VW`) when the map-select menu is open.
pub unsafe fn tach_override_value(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) -> Option<u16> {
    let (_, map_count) = unsafe { ensure_state_initialized(state, cal) };
    let menu_ticks = unsafe { read_volatile(&raw const (*state).menu_ticks) };
    if menu_ticks == 0 {
        return None;
    }
    let pending = clamp_map_slot(
        unsafe { read_volatile(&raw const (*state).pending_map) },
        map_count,
    );
    let step = unsafe { read_volatile(&raw const (*cal).tach_step_raw) };
    let prod = ((pending as u32) + 1) * (step as u32);
    Some(if prod > u16::MAX as u32 {
        u16::MAX
    } else {
        prod as u16
    })
}

/// Evaluate the active map's 2D `(X = N, Y = gear)` `put_sp` setpoint and cap `stock_put_sp`.
pub unsafe fn evaluate_map_put_sp(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_put_sp: u16,
    rpm_n: u16,
    gear: u8,
) -> u16 {
    let (active_map, _) = unsafe { ensure_state_initialized(state, cal) };
    let map_idx = (active_map as usize).min(NUM_MAPS - 1);

    let x_axis = unsafe { &raw const (*cal).put_sp_x_n_rpm };
    let y_axis = unsafe { &raw const (*cal).put_sp_y_gear };
    let table = unsafe { (&raw const (*cal).put_sp_maps[0]).add(map_idx) };

    let map_put_sp = lookup_2d_u16_volatile(x_axis, y_axis, table, rpm_n, gear as u16);
    unsafe { write_volatile(&raw mut (*state).last_map_put_sp, map_put_sp) };

    stock_put_sp.min(map_put_sp)
}

/// Target-generic NVM load hook over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_nvm_load<T: MultiMapAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    nvm_buf: *const u16,
) {
    unsafe {
        nvm_load_state(state, cal, nvm_buf);
        T::call_stock_nvm_load(nvm_buf);
    }
}

/// Target-generic NVM store hook over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_nvm_store<T: MultiMapAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    nvm_buf: *mut u16,
) {
    unsafe {
        nvm_store_state(state, cal, nvm_buf);
        T::call_stock_nvm_store(nvm_buf);
    }
}

/// Target-generic NVM default/reset hook over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_nvm_reset<T: MultiMapAsw>(state: *mut MultiMapState, cal: *const MultiMapCal) {
    unsafe {
        nvm_reset_state(state, cal);
        T::call_stock_nvm_reset();
    }
}

/// Target-generic 10 ms cruise-stalk map-switching hook over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_cruise_task<T: EngineSignals + MultiMapSignals + MultiMapAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    let inputs = unsafe {
        SwitchInputs {
            rpm_n: T::read_engine_speed_n(),
            pedal_pv_av_h: T::read_pedal_pv_av_h(),
            brake_bls: T::read_brake_bls(),
            cruise_off: T::read_cruise_off(),
            cruise_resu: T::read_cruise_resu(),
            cruise_set: T::read_cruise_set(),
            cruise_up: T::read_cruise_up(),
            cruise_down: T::read_cruise_down(),
            cruise_main: T::read_cruise_main(),
            vlc_state: T::read_vlc_state(),
        }
    };
    if unsafe { step_switch_state(state, cal, inputs) } {
        unsafe { T::call_stock_cruise_task() };
    }
}

/// Target-generic cluster tachometer display hook over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_tach_display<T: MultiMapSignals + MultiMapAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
) {
    unsafe {
        T::call_stock_tach_display_task();
        if let Some(tach_raw) = tach_override_value(state, cal) {
            T::write_tach_display_n(tach_raw);
        }
    }
}

/// Target-generic `put_sp` 2D lookup hook (`X = N`, `Y = gear`) over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_put_sp_lookup<T: EngineSignals + MultiMapSignals + Map2dLookupAsw>(
    state: *mut MultiMapState,
    cal: *const MultiMapCal,
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    let stock_put_sp = unsafe { T::srv_map_2d_lookup_u16(stock_map_ptr, x_dist, y_dist) };
    let rpm_n = unsafe { T::read_engine_speed_n() };
    let gear = unsafe { T::read_actual_gear() };
    unsafe { evaluate_map_put_sp(state, cal, stock_put_sp, rpm_n, gear) as u32 }
}

// ============================================================================
// TriCore TC1791 `extern "C"` Hook Entry Points (`KEEP(*(.text.scoom_*))`)
// ============================================================================

#[cfg(feature = "target-s50")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_nvm_load(nvm_buf: *const u16) {
    unsafe { run_nvm_load::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL, nvm_buf) };
}

#[cfg(feature = "target-s50")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_nvm_store(nvm_buf: *mut u16) {
    unsafe {
        run_nvm_store::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL, nvm_buf)
    };
}

#[cfg(feature = "target-s50")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_nvm_reset() {
    unsafe { run_nvm_reset::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[cfg(feature = "target-s50")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_cruise_task() {
    unsafe { run_cruise_task::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[cfg(feature = "target-s50")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_tach_display() {
    unsafe { run_tach_display::<ActiveTarget>(MULTIMAP_STATE.get(), &raw const MULTIMAP_CAL) };
}

#[cfg(feature = "target-s50")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_mm_put_sp_lookup(
    stock_map_ptr: *const u16,
    x_dist: *const u8,
    y_dist: *const u8,
) -> u32 {
    unsafe {
        run_put_sp_lookup::<ActiveTarget>(
            MULTIMAP_STATE.get(),
            &raw const MULTIMAP_CAL,
            stock_map_ptr,
            x_dist,
            y_dist,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::{offset_of, size_of};
    use simos18::signals::{RoRamVar, RwRamVar};
    use simos18::targets::{A05, S50};
    use std::cell::Cell;

    thread_local! {
        static MOCK_RPM: Cell<u16> = const { Cell::new(3500) };
        static MOCK_GEAR: Cell<u8> = const { Cell::new(3) };
        static MOCK_PEDAL: Cell<u16> = const { Cell::new(0) };
        static MOCK_BRAKE: Cell<bool> = const { Cell::new(false) };
        static MOCK_CRUISE_OFF: Cell<bool> = const { Cell::new(false) };
        static MOCK_CRUISE_RESU: Cell<bool> = const { Cell::new(false) };
        static MOCK_CRUISE_SET: Cell<bool> = const { Cell::new(false) };
        static MOCK_CRUISE_UP: Cell<bool> = const { Cell::new(false) };
        static MOCK_CRUISE_DOWN: Cell<bool> = const { Cell::new(false) };
        static MOCK_CRUISE_MAIN: Cell<bool> = const { Cell::new(false) };
        static MOCK_VLC_STATE: Cell<u8> = const { Cell::new(0) };
        static MOCK_TACH_OUT: Cell<u16> = const { Cell::new(0) };
        static MOCK_STOCK_PUT_SP: Cell<u16> = const { Cell::new(36000) };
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
        const PEDAL_PV_AV_H: RoRamVar<u16> = RoRamVar::new(0);
        const BRAKE_SWITCH_BLS: RoRamVar<u8> = RoRamVar::new(0);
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
        unsafe fn read_pedal_pv_av_h() -> u16 {
            MOCK_PEDAL.with(Cell::get)
        }
        unsafe fn read_brake_bls() -> bool {
            MOCK_BRAKE.with(Cell::get)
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

    impl Map2dLookupAsw for MockEcu {
        const SRV_MAP_2D_LOOKUP_U16_ADDR: usize = 0;

        unsafe fn srv_map_2d_lookup_u16(
            _map_ptr: *const u16,
            _x_dist: *const u8,
            _y_dist: *const u8,
        ) -> u16 {
            MOCK_STOCK_PUT_SP.with(Cell::get)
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
            // Simulate stock tachometer routine writing live engine RPM (e.g. 2200 RPM * 4 = 8800).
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
        MOCK_GEAR.with(|c| c.set(3));
        MOCK_PEDAL.with(|c| c.set(0));
        MOCK_BRAKE.with(|c| c.set(false));
        MOCK_CRUISE_OFF.with(|c| c.set(false));
        MOCK_CRUISE_RESU.with(|c| c.set(false));
        MOCK_CRUISE_SET.with(|c| c.set(false));
        MOCK_CRUISE_UP.with(|c| c.set(false));
        MOCK_CRUISE_DOWN.with(|c| c.set(false));
        MOCK_CRUISE_MAIN.with(|c| c.set(false));
        MOCK_VLC_STATE.with(|c| c.set(0));
        MOCK_TACH_OUT.with(|c| c.set(0));
        MOCK_STOCK_PUT_SP.with(|c| c.set(38000));
        MOCK_CRUISE_CALLS.with(|c| c.set(0));
        MOCK_TACH_CALLS.with(|c| c.set(0));
        MOCK_NVM_LOAD_CALLS.with(|c| c.set(0));
        MOCK_NVM_STORE_CALLS.with(|c| c.set(0));
        MOCK_NVM_RESET_CALLS.with(|c| c.set(0));
    }

    #[test]
    fn binary_layout_of_cal_and_state_is_packed_and_xdf_stable() {
        assert_eq!(size_of::<MultiMapCal>(), 1012);
        assert_eq!(offset_of!(MultiMapCal, map_count), 0x00);
        assert_eq!(offset_of!(MultiMapCal, default_map), 0x01);
        assert_eq!(offset_of!(MultiMapCal, switch_trigger), 0x02);
        assert_eq!(offset_of!(MultiMapCal, debounce_ticks), 0x03);
        assert_eq!(offset_of!(MultiMapCal, enter_hold_ticks), 0x04);
        assert_eq!(offset_of!(MultiMapCal, menu_timeout_ticks), 0x06);
        assert_eq!(offset_of!(MultiMapCal, pedal_enter_thd), 0x08);
        assert_eq!(offset_of!(MultiMapCal, tach_step_raw), 0x0A);
        assert_eq!(offset_of!(MultiMapCal, put_sp_x_n_rpm), 0x0C);
        assert_eq!(offset_of!(MultiMapCal, put_sp_y_gear), 0x24);
        assert_eq!(offset_of!(MultiMapCal, put_sp_maps), 0x34);

        assert_eq!(size_of::<MultiMapState>(), 16);
        assert_eq!(offset_of!(MultiMapState, magic), 0x00);
        assert_eq!(offset_of!(MultiMapState, active_map), 0x04);
        assert_eq!(offset_of!(MultiMapState, pending_map), 0x05);
        assert_eq!(offset_of!(MultiMapState, menu_ticks), 0x0C);
        assert_eq!(offset_of!(MultiMapState, last_map_put_sp), 0x0E);
    }

    #[test]
    fn target_ram_descriptors_match_s50_and_a05_oem_a2ls() {
        assert_eq!(<S50 as MultiMapSignals>::ACTUAL_GEAR.addr(), 0xD000_F39A);
        assert_eq!(<S50 as MultiMapSignals>::CRUISE_OFF.addr(), 0xD000_EEDF);
        assert_eq!(<S50 as MultiMapSignals>::CRUISE_UP.addr(), 0xD000_EEE2);
        assert_eq!(<S50 as MultiMapSignals>::CRUISE_DOWN.addr(), 0xD000_EEDD);
        assert_eq!(<S50 as MultiMapSignals>::TACH_DISPLAY_N.addr(), 0xD001_B308);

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
        cal.default_map = 1; // Map 2 as default when NVM is blank

        // Simulate power-on SRAM garbage in `.patch_ram`.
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
        };

        // 1. Blank stock 104-byte (52 x u16) NVM buffer -> falls back to `cal.default_map` (1).
        let mut nvm_block = [0u16; 52];
        unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
        assert_eq!(state.magic, STATE_MAGIC);
        assert_eq!(state.active_map, 1);
        assert_eq!(state.menu_ticks, 0);
        assert_eq!(MOCK_NVM_LOAD_CALLS.with(Cell::get), 1);

        // 2. Switch to Map 4 (index 3) and run NVM store -> writes tagged slot at +40 bytes (u16[20])
        //    without touching stock bytes 0..=39 (`u16[0..20]`).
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

        // 3. Cold-boot into fresh SRAM garbage -> restores Map 4 (index 3) from NVM!
        state.magic = 0;
        state.active_map = 0;
        unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
        assert_eq!(state.active_map, 3);

        // 4. Out-of-range tagged NVM slot (e.g. map_count lowered from 5 -> 3) falls back safely.
        cal.map_count = 3;
        unsafe { run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, nvm_block.as_ptr()) };
        assert_eq!(state.active_map, 1);

        // 5. NVM reset restores default map.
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

        // Short press (< 10 ticks) on Cruise Cancel must NOT enter map-select menu.
        MOCK_CRUISE_OFF.with(|c| c.set(true));
        for _ in 0..9 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        assert_eq!(state.menu_ticks, 0);
        MOCK_CRUISE_OFF.with(|c| c.set(false));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(state.enter_hold_count, 0);

        // Tachometer shows normal engine RPM while menu is closed.
        unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(MOCK_TACH_OUT.with(Cell::get), 8800);

        // Hold Cruise Cancel for 10 ticks -> opens menu on Map 1 (index 0, tach = 4064).
        MOCK_CRUISE_OFF.with(|c| c.set(true));
        for _ in 0..10 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        assert_eq!(state.menu_ticks, 20);
        assert_eq!(state.pending_map, 0);
        unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(MOCK_TACH_OUT.with(Cell::get), DEFAULT_TACH_STEP_RAW);

        // Release Cruise Cancel -> unlatches entry and begins countdown.
        MOCK_CRUISE_OFF.with(|c| c.set(false));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(state.entry_latched, 0);

        // Press Cruise `+` twice (3 ticks debounced each, held extra ticks to verify single-edge latch).
        for expected_slot in [1u8, 2u8] {
            MOCK_CRUISE_UP.with(|c| c.set(true));
            for _ in 0..6 {
                unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
            }
            assert_eq!(state.pending_map, expected_slot);
            // Active map has NOT changed yet while previewing!
            assert_eq!(state.active_map, 0);
            unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
            assert_eq!(
                MOCK_TACH_OUT.with(Cell::get),
                (expected_slot as u16 + 1) * DEFAULT_TACH_STEP_RAW
            );

            MOCK_CRUISE_UP.with(|c| c.set(false));
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }

        // Press Cruise `-` once -> steps back from slot 2 (Map 3) to slot 1 (Map 2).
        MOCK_CRUISE_DOWN.with(|c| c.set(true));
        for _ in 0..3 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        MOCK_CRUISE_DOWN.with(|c| c.set(false));
        assert_eq!(state.pending_map, 1);

        // Let menu timeout expire -> auto-commits slot 1 (Map 2) and restores normal tachometer!
        let cruise_calls_before = MOCK_CRUISE_CALLS.with(Cell::get);
        while state.menu_ticks > 0 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        // Stock cruise task was suppressed while menu was open (since VLCSt != 2).
        assert_eq!(MOCK_CRUISE_CALLS.with(Cell::get), cruise_calls_before);
        assert_eq!(state.active_map, 1);
        unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(MOCK_TACH_OUT.with(Cell::get), 8800);

        // Re-open menu, step to slot 3 (Map 4), and immediately confirm via Cruise `SET`!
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
    fn active_vlc_cruise_control_is_not_interrupted_and_engine_off_pedal_mode_wraps() {
        reset_mocks();
        let mut cal = MultiMapCal::default_cal();
        cal.map_count = 3;
        cal.switch_trigger = TRIGGER_ENGINE_OFF_PEDAL;
        cal.enter_hold_ticks = 4;
        cal.debounce_ticks = 2;
        cal.menu_timeout_ticks = 30;
        cal.pedal_enter_thd = 500;

        let mut state = MultiMapState::zeroed();

        // Engine running (`n = 2200`) -> full pedal must NEVER enter engine-off menu!
        MOCK_RPM.with(|c| c.set(2200));
        MOCK_PEDAL.with(|c| c.set(900));
        for _ in 0..10 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        assert_eq!(state.menu_ticks, 0);

        // Engine off (`n = 0`) + pedal >= 500 -> opens menu, brake taps wrap 0 -> 1 -> 2 -> 0!
        MOCK_RPM.with(|c| c.set(0));
        for _ in 0..4 {
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }
        assert!(state.menu_ticks > 0);
        MOCK_PEDAL.with(|c| c.set(0));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };

        for expected in [1u8, 2, 0] {
            MOCK_BRAKE.with(|c| c.set(true));
            for _ in 0..2 {
                unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
            }
            assert_eq!(state.pending_map, expected);
            MOCK_BRAKE.with(|c| c.set(false));
            unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        }

        // Verify stock cruise task still runs if VLC speed regulation is active (VLCSt == 2 & main).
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

        // Configure distinct per-map & per-gear boost targets (raw = hPa * 12.060177):
        // Map 0 (Low boost): flat 20,000 raw (~1658 hPa) across all gears/RPMs.
        cal.put_sp_maps[0] = [[20_000; PUT_SP_X_LEN]; PUT_SP_Y_LEN];

        // Map 1 (Traction-by-gear boost):
        //   Gear 1: 22,000 @ 3000 RPM (x[2]) -> 24,000 @ 3500 RPM (x[3])
        //   Gear 2: 26,000 @ 3000 RPM (x[2]) -> 28,000 @ 3500 RPM (x[3])
        //   Gear 3..=7: 32,000 @ 3000 RPM (x[2]) -> 36,000 @ 3500 RPM (x[3])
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

        let dummy_map = [0u16; 4];
        let dummy_dist = [0u8; 4];

        // 1. WOT on Map 0 (stock requests 38,000) -> capped to 20,000.
        MOCK_STOCK_PUT_SP.with(|c| c.set(38_000));
        MOCK_RPM.with(|c| c.set(3250));
        MOCK_GEAR.with(|c| c.set(3));
        let out_m0 = unsafe {
            run_put_sp_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                dummy_map.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        };
        assert_eq!(out_m0, 20_000);
        assert_eq!(state.last_map_put_sp, 20_000);

        // 2. Switch to Map 1 -> check 3250 RPM (midpoint between 3000 & 3500) across Gears 1, 2, 3, and clamped Gear 9!
        state.active_map = 1;

        MOCK_GEAR.with(|c| c.set(1));
        let out_g1 = unsafe {
            run_put_sp_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                dummy_map.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        };
        assert_eq!(out_g1, 23_000); // Midpoint(22000, 24000)

        MOCK_GEAR.with(|c| c.set(2));
        let out_g2 = unsafe {
            run_put_sp_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                dummy_map.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        };
        assert_eq!(out_g2, 27_000); // Midpoint(26000, 28000)

        MOCK_GEAR.with(|c| c.set(3));
        let out_g3 = unsafe {
            run_put_sp_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                dummy_map.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        };
        assert_eq!(out_g3, 34_000); // Midpoint(32000, 36000)

        // Out-of-range gear (e.g. CAN error 15) saturates safely to gear 7 row without OOB read.
        MOCK_GEAR.with(|c| c.set(15));
        let out_g15 = unsafe {
            run_put_sp_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                dummy_map.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        };
        assert_eq!(out_g15, 34_000);

        // 3. Part-throttle / idle (`stock_put_sp = 9,500` < `map_put_sp = 34,000`) passes stock request unchanged!
        MOCK_STOCK_PUT_SP.with(|c| c.set(9_500));
        let out_pt = unsafe {
            run_put_sp_lookup::<MockEcu>(
                &raw mut state,
                &raw const cal,
                dummy_map.as_ptr(),
                dummy_dist.as_ptr(),
                dummy_dist.as_ptr(),
            )
        };
        assert_eq!(out_pt, 9_500);
        assert_eq!(state.last_map_put_sp, 34_000);
    }

    #[test]
    fn resume_trigger_and_degenerate_cal_bounds_never_panic_or_overflow() {
        reset_mocks();
        let mut cal = MultiMapCal::default_cal();
        // Pathological tuner edits: 0 maps, default_map=250, 0 hold/timeout/debounce, huge tach step.
        cal.map_count = 0;
        cal.default_map = 250;
        cal.switch_trigger = TRIGGER_CRUISE_RESUME;
        cal.debounce_ticks = 0;
        cal.enter_hold_ticks = 0;
        cal.menu_timeout_ticks = 0;
        cal.tach_step_raw = 60_000;

        let mut state = MultiMapState::zeroed();

        // Null NVM pointers must be tolerated safely.
        unsafe {
            run_nvm_load::<MockEcu>(&raw mut state, &raw const cal, core::ptr::null());
            run_nvm_store::<MockEcu>(&raw mut state, &raw const cal, core::ptr::null_mut());
        }
        assert_eq!(state.active_map, 0);

        // Resume trigger enters on 1 tick (clamped from 0 -> 1).
        cal.map_count = 99; // clamped to NUM_MAPS (5)
        MOCK_CRUISE_RESU.with(|c| c.set(true));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(state.menu_ticks, 1);

        // Step up to slot 1 -> tach 2 * 60_000 saturates cleanly to u16::MAX (65535).
        MOCK_CRUISE_RESU.with(|c| c.set(false));
        MOCK_CRUISE_UP.with(|c| c.set(true));
        unsafe { run_cruise_task::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(state.pending_map, 1);
        unsafe { run_tach_display::<MockEcu>(&raw mut state, &raw const cal) };
        assert_eq!(MOCK_TACH_OUT.with(Cell::get), u16::MAX);
    }
}
