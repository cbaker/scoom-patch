//! Signed `i8` calibration helpers (clamps and saturating casts).

/// Clamp `val` to `[min, max]`.
#[inline]
pub const fn clamp_i8(val: i8, min: i8, max: i8) -> i8 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

/// Saturate an `i32` into `i8` (`-128..=127`), matching TC1791 `sat.b`.
#[inline(always)]
pub const fn sat_i8(val: i32) -> i8 {
    if val <= i8::MIN as i32 {
        i8::MIN
    } else if val >= i8::MAX as i32 {
        i8::MAX
    } else {
        val as i8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_i8_clamp_and_sat() {
        assert_eq!(clamp_i8(-20, -10, 10), -10);
        assert_eq!(clamp_i8(20, -10, 10), 10);
        assert_eq!(clamp_i8(3, -10, 10), 3);

        assert_eq!(sat_i8(-200), -128);
        assert_eq!(sat_i8(-12), -12);
        assert_eq!(sat_i8(200), 127);
    }
}
