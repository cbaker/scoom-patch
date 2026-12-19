//! NVM persistence hooks for saving and restoring `active_map` across ignition cycles.

use crate::antilag::reset_ral_state;
use crate::cal::{
    MultiMapCal, MultiMapState, NVM_SLOT_U16_INDEX, NVM_TAG_MASK, NVM_TAG_VALUE, STATE_MAGIC,
    ensure_state_initialized, read_default_map, read_effective_map_count, reset_flex_state,
};
use core::ptr::{read_volatile, write_volatile};
use simos18::signals::MultiMapAsw;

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
        reset_flex_state(state);
        reset_ral_state(state);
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
