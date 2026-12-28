//! Clean-room `free_sap` patch for Continental Simos 18 / 18.10.
//!
//! Detaches the Secondary Air (`SAIR`) control logic from the physical Secondary Air Pump (SAP)
//! hardware output wrapper by hooking its entry point with a `j` jump to [`scoom_free_sap_noop`],
//! which compiles to a bare `ret` (`00 90`). Because `j` preserves `a11`, jumping to `ret`
//! returns immediately to the wrapper's caller with no stack or register side effects —
//! functionally equivalent to replacing the wrapper's first instruction with `ret` in place.
//!
//! ## Underlying Hardware Output
//!
//! Both stock wrappers forward the requested pump state (`d4`) to the low-level BSW DIO/MSC
//! output writer for channel `0x2003` (`8195`), which read-modify-writes **bit 3** of TC1791
//! **`MSC1_DD` (`0xF000091C`)** over the MSC1 bus to the external smart power-stage IC.
//!
//! ```text
//! mov   d5,d4          ; <- replaced with `j scoom_free_sap_noop`
//! mov.u d4,#0x2003     ; MSC1_DD bit 3
//! j     bsw_dio_write
//! ```
//!
//! BSW startup initialization calls the low-level writer directly with `(0x2003, 0)`, so the
//! SAP relay output stays initialized OFF at boot and is never overwritten by `SAIR` afterward.
//!
//! ## Hook Sites & Callers
//!
//! | Target | Wrapper / Hook Site | BSW Writer | Direct Callers (`SAIR`) | BSW Init Call |
//! | :--- | :--- | :--- | :--- | :--- |
//! | `s50` (`SC800S50`) | `0x800A6738` | `0x800A7ADC` | `0x80107F02`, `0x808F8F20`, `0x808F9A30` | `0x800E0616` |
//! | `a05` (`SCGA050`)  | `0x80096710` | `0x8009978C` | `0x80987D06`, `0x809D9866` | `0x809A84DA` |
//!
//! None of the callers inspect `d2` (the wrapper returns `void`), and neither wrapper has any
//! mid-function branch targets.
//!
//! ## Caveats
//!
//! - ASW state flags (`lv_sap`: `0xD00015F2` on S50, `0xD000117E` on A05) continue updating
//!   normally in RAM.
//! - Secondary Air Valve (`SAV`, controlled by `lv_sav[0]`: `0xD00015FE` on S50, `0xD000118A`
//!   on A05) is untouched.
//! - Secondary air flow/pressure diagnostics and DTCs are not disabled by this patch.

#![cfg_attr(target_os = "none", no_std)]

/// TriCore `extern "C"` hook entry point turning the SAP hardware output wrapper into a no-op.
#[unsafe(no_mangle)]
pub extern "C" fn scoom_free_sap_noop(_enable: u8) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noop_accepts_off_and_on_states() {
        scoom_free_sap_noop(0);
        scoom_free_sap_noop(1);
    }
}
