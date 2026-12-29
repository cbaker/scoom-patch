//! Reusable `.patch_ram` (`NOLOAD` scratch RAM) state containers and periodic-task
//! driver-input helpers shared across stateful Simos 18 / 18.10 patches.

use core::cell::UnsafeCell;

/// `#[repr(transparent)]` `Sync` wrapper around `UnsafeCell<T>` for placing mutable
/// patch runtime state in `.patch_ram` (`DSPR` or `LMU_RAM`) without `static mut` references.
///
/// # Safety
/// Patch authors must access fields through raw pointers (`read_volatile` / `write_volatile`)
/// and ensure concurrent ASW tasks either own disjoint fields or run at the same priority.
#[repr(transparent)]
pub struct PatchStateCell<T>(UnsafeCell<T>);

unsafe impl<T> Sync for PatchStateCell<T> {}

impl<T> PatchStateCell<T> {
    #[inline(always)]
    pub const fn new(val: T) -> Self {
        Self(UnsafeCell::new(val))
    }

    #[inline(always)]
    pub const fn get(&self) -> *mut T {
        self.0.get()
    }
}

/// Sentinel stored in `poll_debounced_edge` counters once a rising edge has fired;
/// cleared back to `0` when the input is released.
pub const DEBOUNCE_LATCHED: u8 = 0xFF;

/// Single-byte edge-triggered button debouncer for periodic ASW tasks (e.g. 10 ms tick).
///
/// - Increments `*counter` while `pressed` is `true` until reaching `threshold` (clamped
///   to `1..=254` internally so `0` fires on the first pressed tick and `0xFF` never
///   collides with `DEBOUNCE_LATCHED`).
/// - Returns `true` **once** per press, latching `*counter = DEBOUNCE_LATCHED` until
///   `pressed` returns to `false`.
/// - Pre-initializing `*counter = DEBOUNCE_LATCHED` when entering a menu suppresses any
///   button that was already held prior to entry until it is released first.
#[inline]
pub fn poll_debounced_edge(counter: &mut u8, pressed: bool, threshold: u8) -> bool {
    if !pressed {
        *counter = 0;
        return false;
    }
    if *counter == DEBOUNCE_LATCHED {
        return false;
    }
    let eff_threshold = if threshold == 0 {
        1
    } else if threshold == DEBOUNCE_LATCHED {
        DEBOUNCE_LATCHED - 1
    } else {
        threshold
    };
    let next = counter.saturating_add(1);
    if next >= eff_threshold {
        *counter = DEBOUNCE_LATCHED;
        true
    } else {
        *counter = next;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_state_cell_exposes_mutable_pointer() {
        static CELL: PatchStateCell<u32> = PatchStateCell::new(0);
        unsafe {
            core::ptr::write_volatile(CELL.get(), 0x5343_4D4D);
            assert_eq!(core::ptr::read_volatile(CELL.get()), 0x5343_4D4D);
        }
    }

    #[test]
    fn debounced_edge_fires_once_per_press_and_respects_prelatched_hold() {
        let mut cnt = 0u8;

        // 3-tick threshold: ticks 1 and 2 return false, tick 3 fires once, ticks 4+ stay latched.
        assert!(!poll_debounced_edge(&mut cnt, true, 3));
        assert!(!poll_debounced_edge(&mut cnt, true, 3));
        assert!(poll_debounced_edge(&mut cnt, true, 3));
        assert_eq!(cnt, DEBOUNCE_LATCHED);
        assert!(!poll_debounced_edge(&mut cnt, true, 3));

        // Release resets counter so next press can fire again.
        assert!(!poll_debounced_edge(&mut cnt, false, 3));
        assert_eq!(cnt, 0);

        // Pre-latched button at menu entry must be released before firing.
        cnt = DEBOUNCE_LATCHED;
        assert!(!poll_debounced_edge(&mut cnt, true, 1));
        assert!(!poll_debounced_edge(&mut cnt, false, 1));
        assert!(poll_debounced_edge(&mut cnt, true, 1));
    }

    #[test]
    fn proof_debounced_edge_single_fire_and_latch_immunity() {
        for threshold in [1u8, 2, 5, 50, 250] {
            let mut cnt = 0u8;
            let mut fires = 0u32;
            for tick in 1..=(threshold as u16 + 20) {
                if poll_debounced_edge(&mut cnt, true, threshold) {
                    fires += 1;
                    assert_eq!(tick, threshold as u16);
                }
            }
            assert_eq!(fires, 1, "threshold={threshold} must fire exactly once");
            assert_eq!(cnt, DEBOUNCE_LATCHED);

            // Release resets counter.
            assert!(!poll_debounced_edge(&mut cnt, false, threshold));
            assert_eq!(cnt, 0);

            // Pre-latched state suppresses all held ticks until release.
            cnt = DEBOUNCE_LATCHED;
            for _ in 0..300 {
                assert!(!poll_debounced_edge(&mut cnt, true, threshold));
            }
            assert!(!poll_debounced_edge(&mut cnt, false, threshold));
            assert_eq!(cnt, 0);
        }
    }
}
