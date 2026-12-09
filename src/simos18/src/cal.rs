//! Calibration math & lookup table helpers commonly used in Simos 18 ECU patches.
//!
//! All functions avoid panics, division-by-zero, and float exceptions so the
//! transpiled C stays compact and deterministic on TC1791.

/// Clamp `val` to `[min, max]`.
#[inline]
pub const fn clamp_u16(val: u16, min: u16, max: u16) -> u16 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

/// Clamp `val` to `[min, max]`.
#[inline]
pub const fn clamp_i16(val: i16, min: i16, max: i16) -> i16 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

/// Linear 1D table interpolation over a monotonically non-decreasing `u16` axis.
///
/// Out-of-range inputs saturate to the first or last table entry.
pub fn lookup_1d_u16<const N: usize>(axis: &[u16; N], values: &[u16; N], x: u16) -> u16 {
    if N == 0 {
        return 0;
    }
    if x <= axis[0] || N == 1 {
        return values[0];
    }
    if x >= axis[N - 1] {
        return values[N - 1];
    }

    let mut i = 0;
    while i + 1 < N {
        let x0 = axis[i];
        let x1 = axis[i + 1];
        if x <= x1 {
            let span = x1.saturating_sub(x0) as u32;
            if span == 0 {
                return values[i];
            }
            let pos = (x - x0) as u32;
            let y0 = values[i] as i32;
            let y1 = values[i + 1] as i32;
            let delta = y1 - y0;
            // Fixed-point interpolation rounded toward zero.
            let interp = y0 + ((delta * (pos as i32)) / (span as i32));
            return interp as u16;
        }
        i += 1;
    }

    values[N - 1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lookup_1d_u16_basic() {
        let axis = [1000u16, 2000, 4000, 6000];
        let vals = [100u16, 200, 400, 300];

        assert_eq!(lookup_1d_u16(&axis, &vals, 500), 100);
        assert_eq!(lookup_1d_u16(&axis, &vals, 1000), 100);
        assert_eq!(lookup_1d_u16(&axis, &vals, 1500), 150);
        assert_eq!(lookup_1d_u16(&axis, &vals, 3000), 300);
        assert_eq!(lookup_1d_u16(&axis, &vals, 5000), 350);
        assert_eq!(lookup_1d_u16(&axis, &vals, 7000), 300);
    }
}
