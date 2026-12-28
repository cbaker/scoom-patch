//! `immo_off` patch for Simos 18 / 18.10.
//!
//! Hooks an ASW RAM-byte getter that feeds the immobilizer status checks:
//!
//! ```text
//! movh.a a15,#hi
//! ld.bu  d2,[a15]off      ; <- replaced (stock: 39 f2 .. ..)
//! ret
//! ```
//!
//! The `ld.bu` is replaced with a `j` to [`scoom_immo_off_const`], returning [`FORCED_VALUE`]
//! in `d2`. Because `j` leaves `a11` intact, returning here goes straight back to the caller.
//!
//! | Target | Hook Site (`ld.bu`) | Accessor RAM byte |
//! | :--- | :--- | :--- |
//! | `s50` (`SC800S50`) | `0x8011BC60` | `0xD00107F6` |
//! | `a05` (`SCGA050`)  | `0x800BC6E8` | `0xD00116BA` (structurally matched, unverified) |

#![cfg_attr(target_os = "none", no_std)]

/// Constant returned in place of the accessor's RAM byte (`0x58` / `88`).
pub const FORCED_VALUE: u8 = 0x58;

/// Returns [`FORCED_VALUE`].
#[inline(always)]
pub const fn forced_value() -> u8 {
    FORCED_VALUE
}

/// Hook entry point replacing `ld.bu d2,[a15]off`.
#[unsafe(no_mangle)]
pub extern "C" fn scoom_immo_off_const() -> u8 {
    forced_value()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_immo_off_constant() {
        assert_eq!(forced_value(), 0x58);
        assert_eq!(scoom_immo_off_const(), 0x58);
    }
}
