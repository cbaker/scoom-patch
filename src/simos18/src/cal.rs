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

/// Volatile 1D table interpolation over `u16` flash calibration arrays (`CAL_CAVE`).
///
/// Reads axis and table elements with `read_volatile` so LLVM fat-LTO cannot constant-fold
/// default compile-time values that tuners later modify in flash (`.xdf` / WinOLS).
pub fn lookup_1d_u16_volatile<const N: usize>(
    axis: *const [u16; N],
    values: *const [u16; N],
    x: u16,
) -> u16 {
    if N == 0 {
        return 0;
    }
    let axis_ptr = axis as *const u16;
    let val_ptr = values as *const u16;

    let first_x = unsafe { core::ptr::read_volatile(axis_ptr) };
    if x <= first_x || N == 1 {
        return unsafe { core::ptr::read_volatile(val_ptr) };
    }
    let last_x = unsafe { core::ptr::read_volatile(axis_ptr.add(N - 1)) };
    if x >= last_x {
        return unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) };
    }

    let mut i = 0;
    let mut x0 = first_x;
    while i + 1 < N {
        let x1 = unsafe { core::ptr::read_volatile(axis_ptr.add(i + 1)) };
        if x <= x1 {
            let y0 = unsafe { core::ptr::read_volatile(val_ptr.add(i)) } as i32;
            let span = x1.saturating_sub(x0) as u32;
            if span == 0 {
                return y0 as u16;
            }
            let pos = (x - x0) as u32;
            let y1 = unsafe { core::ptr::read_volatile(val_ptr.add(i + 1)) } as i32;
            let interp = y0 + (((y1 - y0) * (pos as i32)) / (span as i32));
            return interp as u16;
        }
        x0 = x1;
        i += 1;
    }

    unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) }
}

/// Linear 1D table interpolation over a monotonically non-decreasing `u8` axis.
///
/// Out-of-range inputs saturate to the first or last table entry.
pub fn lookup_1d_u8<const N: usize>(axis: &[u8; N], values: &[u8; N], x: u8) -> u8 {
    lookup_1d_u8_volatile(&raw const *axis, &raw const *values, x)
}

/// Volatile 1D table interpolation over `u8` flash calibration arrays (`CAL_CAVE`).
///
/// Reads axis and table elements with `read_volatile` so LLVM fat-LTO cannot constant-fold
/// default compile-time values that tuners later modify in flash (`.xdf` / WinOLS).
pub fn lookup_1d_u8_volatile<const N: usize>(
    axis: *const [u8; N],
    values: *const [u8; N],
    x: u8,
) -> u8 {
    if N == 0 {
        return 0;
    }
    let axis_ptr = axis as *const u8;
    let val_ptr = values as *const u8;

    let first_x = unsafe { core::ptr::read_volatile(axis_ptr) };
    if x <= first_x || N == 1 {
        return unsafe { core::ptr::read_volatile(val_ptr) };
    }
    let last_x = unsafe { core::ptr::read_volatile(axis_ptr.add(N - 1)) };
    if x >= last_x {
        return unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) };
    }

    let mut i = 0;
    let mut x0 = first_x;
    while i + 1 < N {
        let x1 = unsafe { core::ptr::read_volatile(axis_ptr.add(i + 1)) };
        if x <= x1 {
            let y0 = unsafe { core::ptr::read_volatile(val_ptr.add(i)) } as i32;
            let span = x1.saturating_sub(x0) as i32;
            if span == 0 {
                return y0 as u8;
            }
            let pos = (x - x0) as i32;
            let y1 = unsafe { core::ptr::read_volatile(val_ptr.add(i + 1)) } as i32;
            let interp = y0 + (((y1 - y0) * pos) / span);
            return interp as u8;
        }
        x0 = x1;
        i += 1;
    }

    unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) }
}

/// Bilinear 2D table interpolation over monotonically non-decreasing `x_axis` and `y_axis`.
///
/// Storage layout is row-major `map[y_index][x_index]` (`NY` rows of `NX` columns), matching
/// standard TunerPro `.xdf` row/column conventions. Out-of-range inputs saturate to endpoints.
pub fn lookup_2d_u16<const NX: usize, const NY: usize>(
    x_axis: &[u16; NX],
    y_axis: &[u16; NY],
    map: &[[u16; NX]; NY],
    x: u16,
    y: u16,
) -> u16 {
    lookup_2d_u16_volatile(
        &raw const *x_axis,
        &raw const *y_axis,
        &raw const *map,
        x,
        y,
    )
}

/// Volatile bilinear 2D table interpolation for flash-resident `CAL_CAVE` tables.
///
/// Fast-paths exact Y-axis hits (such as integer gears `0..=7`) to a single 1D X lookup.
pub fn lookup_2d_u16_volatile<const NX: usize, const NY: usize>(
    x_axis: *const [u16; NX],
    y_axis: *const [u16; NY],
    map: *const [[u16; NX]; NY],
    x: u16,
    y: u16,
) -> u16 {
    if NX == 0 || NY == 0 {
        return 0;
    }
    let y_ptr = y_axis as *const u16;
    let row_base = map as *const [u16; NX];

    let first_y = unsafe { core::ptr::read_volatile(y_ptr) };
    if y <= first_y || NY == 1 {
        return lookup_1d_u16_volatile(x_axis, row_base, x);
    }
    let last_y = unsafe { core::ptr::read_volatile(y_ptr.add(NY - 1)) };
    if y >= last_y {
        return lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(NY - 1) }, x);
    }

    let mut iy = 0;
    let mut y0 = first_y;
    while iy + 1 < NY {
        let y1 = unsafe { core::ptr::read_volatile(y_ptr.add(iy + 1)) };
        if y <= y1 {
            if y == y0 || y1 <= y0 {
                return lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy) }, x);
            }
            if y == y1 {
                return lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy + 1) }, x);
            }
            let z0 = lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy) }, x) as i32;
            let z1 = lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy + 1) }, x) as i32;
            let span = (y1 - y0) as i32;
            let pos = (y - y0) as i32;
            return (z0 + (((z1 - z0) * pos) / span)) as u16;
        }
        y0 = y1;
        iy += 1;
    }

    lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(NY - 1) }, x)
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

    #[test]
    fn test_lookup_2d_u16_rpm_by_gear_and_bilinear() {
        let x_rpm = [2000u16, 4000, 6000];
        let y_gear = [0u16, 1, 2, 3];
        let map = [
            [12000u16, 14000, 14000], // gear 0 (neutral)
            [18000u16, 22000, 20000], // gear 1
            [20000u16, 26000, 24000], // gear 2
            [22000u16, 30000, 28000], // gear 3+
        ];

        // Exact gear row + interpolated RPM
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 3000, 1), 20000);
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 5000, 2), 25000);

        // Out-of-range gear and RPM clamp safely
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 1000, 0), 12000);
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 9000, 7), 28000);

        // Non-unit Y axis bilinear interpolation
        let sparse_gear = [1u16, 3];
        let sparse_map = [[20000u16, 24000, 24000], [24000u16, 32000, 32000]];
        assert_eq!(
            lookup_2d_u16(&x_rpm, &sparse_gear, &sparse_map, 3000, 2),
            25000
        );
    }
}
