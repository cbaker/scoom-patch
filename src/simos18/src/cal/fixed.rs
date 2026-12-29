//! Fixed-point Q7/Q8 constants, scaling, and ramp-step helpers shared across ECU patches.

/// Unity (`1.0x`) weight in Continental Simos 18's standard unsigned Q7 `u8` factor
/// encoding (`0 = 0.0x`, `128 = 1.0x`, `255 ≈ 1.9921875x`).
pub const Q7_UNITY: u8 = 128;

/// Full (`100%`) weight in unsigned Q8 (`0..=255`) blend encoding.
pub const Q8_UNITY: u8 = 255;

/// Scale a signed delta by an unsigned Q7 weight (`0..=255`, `Q7_UNITY = 128 = 1.0x`),
/// truncating toward zero.
#[inline(always)]
pub const fn scale_signed_q7(delta: i32, weight_q7: u8) -> i32 {
    (delta * (weight_q7 as i32)) / (Q7_UNITY as i32)
}

/// Scale an unsigned value by an unsigned Q7 weight (`0..=255`, `Q7_UNITY = 128 = 1.0x`).
#[inline(always)]
pub const fn scale_unsigned_q7(val: u32, weight_q7: u8) -> u32 {
    (val * (weight_q7 as u32)) >> 7
}

/// Compute the per-tick Q8 (`0..=255`) step required to traverse a full ramp in `ticks` ticks.
///
/// `ticks == 0` produces an instant full-scale step (`Q8_UNITY = 255`); otherwise returns
/// `max(1, 255 / ticks)` so the ramp always makes forward progress.
#[inline(always)]
pub const fn ramp_step_q8(ticks: u8) -> u8 {
    if ticks == 0 {
        Q8_UNITY
    } else {
        let step = (Q8_UNITY as u16) / (ticks as u16);
        if step == 0 { 1 } else { step as u8 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_q7_scaling() {
        assert_eq!(scale_signed_q7(400, Q7_UNITY), 400);
        assert_eq!(scale_signed_q7(400, 64), 200);
        assert_eq!(scale_signed_q7(-200, 64), -100);
        // Truncates toward zero on negative odd fractions.
        assert_eq!(scale_signed_q7(-3, 64), -1);
        assert_eq!(scale_unsigned_q7(1000, 64), 500);
    }

    #[test]
    fn test_ramp_step_q8() {
        assert_eq!(ramp_step_q8(0), Q8_UNITY);
        assert_eq!(ramp_step_q8(1), Q8_UNITY);
        assert_eq!(ramp_step_q8(10), 25);
        assert_eq!(ramp_step_q8(15), 17);
        assert_eq!(ramp_step_q8(255), 1);
    }

    #[test]
    fn proof_ramp_step_q8_always_terminates_exhaustive() {
        assert_eq!(ramp_step_q8(0), Q8_UNITY);
        for ticks in 0u8..=u8::MAX {
            let step = ramp_step_q8(ticks);
            assert!(step >= 1, "ramp_step_q8({ticks}) must be >= 1 to terminate");
            let steps_to_full = (Q8_UNITY as u16).div_ceil(step as u16);
            assert!(
                steps_to_full <= Q8_UNITY as u16,
                "ramp_step_q8({ticks}) must finish within 255 ticks"
            );
        }
    }

    #[test]
    fn proof_q7_scaling_zero_unity_and_monotonicity() {
        let signed_samples = [
            -32_768i32, -16_384, -1_024, -128, -1, 0, 1, 128, 1_024, 16_384, 32_767,
        ];
        for delta in signed_samples {
            assert_eq!(scale_signed_q7(delta, 0), 0);
            assert_eq!(scale_signed_q7(delta, Q7_UNITY), delta);
            let mut prev = scale_signed_q7(delta, 0);
            for w in 1u8..=u8::MAX {
                let cur = scale_signed_q7(delta, w);
                if delta >= 0 {
                    assert!(cur >= prev);
                } else {
                    assert!(cur <= prev);
                }
                prev = cur;
            }
        }

        let unsigned_samples = [0u32, 1, 127, 128, 255, 1_000, 65_535];
        for val in unsigned_samples {
            assert_eq!(scale_unsigned_q7(val, 0), 0);
            assert_eq!(scale_unsigned_q7(val, Q7_UNITY), val);
            let mut prev = scale_unsigned_q7(val, 0);
            for w in 1u8..=u8::MAX {
                let cur = scale_unsigned_q7(val, w);
                assert!(cur >= prev);
                prev = cur;
            }
        }
    }
}
