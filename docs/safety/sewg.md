# Safety Proof Dossier — `sewg` (Simple External / Pneumatic Wastegate)

- **Source:** [src/patches/sewg/src/lib.rs](../../src/patches/sewg/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/sewg/patch.s50.json) · [patch.a05.json](../../src/patches/sewg/patch.a05.json)
- **CI / Release Artifacts:** `sewg.stp` (`0x0f9337ed`) · `sewg_a05.stp` (`0x5f3325a4`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`sewg` enables direct **RPM × Boost Target (`n`, `put_sp`)** pneumatic / MAC-valve external wastegate control on ECU **pin A21** (`PWM_WG`) **without** setting `c_conf_pin_var = 1` (which on `S50` disables the `RVC` electric coolant rotary valve / thermostat N493) and replaces the stubbed-out `PWM_WG` BSW functions on `A05`.

**Preserved OEM protections:**
- `c_conf_pin_var` remains `0`, keeping `RVC` (coolant rotary valve N493) active on `S50`.
- `c_pwm_wg_frq` is clamped to `[10, 1024]` Hz before division, preventing divide-by-zero and guaranteeing 16-bit GPTA period fit (`1..=35156` on `s50`, `1..=31250` on `a05`).
- Stock `SRV_AXIS_LOOKUP_U16` clamps out-of-range `n` and `put_sp` values to table axis endpoints.
- Stock boost/overboost safety monitors and downstream PID structure remain active; no extra `.cal_cave` or `.patch_ram` is needed.
- On `A05`, `pwm_wg` duty scaling matches OEM `S50` (`((duty_u16 & 0xFFFF) + 1) >> 2`, clamped to `0..=16384`).

## 2. Hook-Site & TriCore EABI Proof

### `s50` (`SC800S50` / `5G0906259L__0002.bin`)

| Hook Site | Symbol | Kind | Align | Target / OEM Routine |
| :--- | :--- | :---: | :---: | :--- |
| `0x80194EC4` | `scoom_sewg_axis1` | `call` | 2 B | Pneumatic X-axis (`n` -> `SRV_AXIS_LOOKUP_U16` `0x80085526`) |
| `0x80194ED8` | `scoom_sewg_axis2` | `call` | 2 B | Pneumatic Y-axis (`put_sp` -> `SRV_AXIS_LOOKUP_U16` `0x80085526`) |
| `0x800A54B0` | `scoom_sewg_pwm_duty` | `j` | 2 B | `bsw_pwm_set_duty(21, duty_14)` (`0x800A8758`) |
| `0x800A54C8` | `scoom_sewg_pwm_freq` | `j` | 2 B | `bsw_pwm_set_period(21, 351562 / clamp_hz)` (`0x800A8728`) |
| `0x800A6744` | `scoom_sewg_sav_noop` | `j` | 2 B | Detaches `SAV` (`SAIR`) from shared PWM ch `21` (pin A21) |

### `a05` (`SCGA050` / `8V0906259Q__0002.bin`)

| Hook Site | Symbol | Kind | Align | Target / OEM Routine |
| :--- | :--- | :---: | :---: | :--- |
| `0x808DC184` | `scoom_sewg_axis1` | `call` | 2 B | Pneumatic X-axis (`n` -> `SRV_AXIS_LOOKUP_U16` `0x80073BE6`) |
| `0x808DC198` | `scoom_sewg_axis2` | `call` | 2 B | Pneumatic Y-axis (`put_sp` -> `SRV_AXIS_LOOKUP_U16` `0x80073BE6`) |
| `0x8007CBC4` | `scoom_sewg_pwm_duty` | `j` | 2 B | Replaces `ret` stub -> `bsw_pwm_set_duty(22, duty_14)` (`0x8009A44C`) |
| `0x8007CBC8` | `scoom_sewg_pwm_freq` | `j` | 2 B | Replaces `ret` stub -> `bsw_pwm_set_period(22, 312500 / clamp_hz)` (`0x8009A41C`) |
| `0x8009671C` | `scoom_sewg_sav_noop` | `j` | 2 B | Detaches `SAV` (`SAIR`) from shared PWM ch `22` (pin A21) |

- All five entry points on both targets are **0-byte-stack leaf functions** with **0 call instructions**.
- Every `kind: "j"` target (`scoom_sewg_pwm_duty`, `scoom_sewg_pwm_freq`, `scoom_sewg_sav_noop`) preserves `%a11`, uses tail-jumps (`ja`) when `index == 0`, and ends in `ret`.

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` (ELF) | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps | Relocs | Hunks |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 104 B | 0 B | 0 B | 0 B | 0 | 1 / 1 | 0 / 0 / 0 | 2 | 6 (124 B) |
| `a05` | 104 B | 0 B | 0 B | 0 B | 0 | 1 / 1 | 0 / 0 / 0 | 2 | 6 (124 B) |

Verified `s50` disassembly (`a05` is structurally identical, using `0xB0009C7C`, `0xB000967A`, channel `22`, `312500` Hz, `0x80073BE6`, `0x8009A44C`, `0x8009A41C`):

```text
80131100 <scoom_sewg_axis1>:
80131100: 91 10 00 2d  movh.a %a2,53249
80131104: b9 24 40 02  ld.hu  %d4,[%a2]9216   ; 0xD0012400 (n)
80131108: d9 22 40 02  lea    %a2,[%a2]9216
8013110c: 9d 84 93 2a  ja     80085526        ; tail-call SRV_AXIS_LOOKUP_U16

80131110 <scoom_sewg_axis2>:
80131110: 91 10 00 2d  movh.a %a2,53249
80131114: b9 24 ee b1  ld.hu  %d4,[%a2]7918   ; 0xD0011EEE (put_sp)
80131118: d9 22 ee b1  lea    %a2,[%a2]7918
8013111c: 9d 84 93 2a  ja     80085526        ; tail-call SRV_AXIS_LOOKUP_U16

80131120 <scoom_sewg_pwm_duty>:
80131120: df 04 0b 80  jne    %d4,0,80131136
80131124: b7 05 10 28  insert %d2,%d5,0,16,16 ; zero-extend u16 duty
80131128: 3b 50 01 40  mov    %d4,21          ; PWM_WG channel (pin A21)
8013112c: 1b 12 00 50  addi   %d5,%d2,1
80131130: 06 e5        sh     %d5,-2          ; scale to 0..=16384
80131132: 9d 85 ac 43  ja     800a8758        ; tail-call bsw_pwm_set_duty
80131136: 00 90        ret

80131138 <scoom_sewg_pwm_freq>:
80131138: df 04 15 80  jne    %d4,0,80131162
8013113c: 37 05 70 20  extr.u %d2,%d5,0,16    ; zero-extend u16 freq_hz
80131140: 3b 00 40 30  mov    %d3,1024
80131144: 8b a2 60 23  max.u  %d2,%d2,10      ; clamp min 10 Hz
80131148: 0b 32 90 21  min.u  %d2,%d2,%d3     ; clamp max 1024 Hz
8013114c: 7b 50 00 30  movh   %d3,5
80131150: 1b a3 d4 35  addi   %d3,%d3,23882   ; 351562 Hz (90 MHz / 256)
80131154: 4b 23 11 22  div.u  %e2,%d3,%d2     ; inline TC1791 unsigned div
80131158: 3b 50 01 40  mov    %d4,21          ; PWM_WG channel (pin A21)
8013115c: 02 25        mov    %d5,%d2
8013115e: 9d 85 94 43  ja     800a8728        ; tail-call bsw_pwm_set_period
80131162: 00 90        ret

80131164 <scoom_sewg_sav_noop>:
80131164: 00 90        ret
```

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Verified `s50` (ch `21`, `351_562 Hz`) & `a05` (ch `22`, `312_500 Hz`) BSW constants match | `sewg::tests::target_bsw_constants_match_s50_and_a05` |
| Exhaustive `0..=65535` duty scaling stays in `0..=16384`, ignores upper 16 bits, matches OEM | `sewg::tests::proof_duty_u16_to_14bit_exhaustive` |
| Exhaustive `0..=65535` frequency values clamp to `10..=1024` Hz, fit `u16`, match stock 50 Hz periods (`0x1B77` / `0x186A`) | `sewg::tests::proof_period_ticks_clamps_and_matches_oem_50hz_exhaustive` |
| `index != 0` is gated off; `SAV` hook is a safe no-op | `sewg::tests::pwm_hooks_gate_on_index_zero_and_sav_is_noop` |
| Full `u16` sweep (`0..=65535`, stride 257 + `u16::MAX`) preserves axis pointers without corruption | `sewg::tests::proof_sewg_axis_hooks_forward_full_u16_range` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| Uncalibrated OEM pneumatic switches/tables after flashing `sewg` | Actuator remains on electric branch, wrong frequency, or unstable boost | **Calibration requirement:** set `lc_idx_bpa_swi = 0`, `lc_idx_bpa_typ = 0`, `lc_bpa_ctl_ena = 0`, `lc_bpa_typ_sel_geol = 0`, leave `c_conf_pin_var = 0`, set `c_pwm_wg_frq` (`25..=33 Hz` for 12 V MAC valve; stock `30 Hz`), re-axis `ip_fac_bpa_sp[0..1]` for `(n, put_sp)`, and calibrate `ip_pwm_wg_opl` / `ip_pwm_wg_opl2` (or direct open-loop `ip_pwm_wg_acr_epc_man`). |
| V465 / G581 / SAV hardware unplugged | Fault codes / limp mode | Disable V465/G581 and SAV diagnostics/DTCs in calibration. |
| `c_conf_pin_var` accidentally set to `1` on `s50` | `RVC` electric thermostat (N493) disabled — engine overheating | **Do not modify `c_conf_pin_var`.** `sewg` leaves it at `0` while safely decoupling `SAV` from pin A21. |
| `c_pwm_wg_frq` set to `0` or `> 1024` Hz | Divide-by-zero or period overflow | Clamped to `[10, 1024]` Hz before `div.u`. |
| Division opcode in `scoom_sewg_pwm_freq` | Worst-case latency on reset init | Runs once at reset via `div.u` (same opcode as OEM `S50` `0x800A54DA`); verified acyclic, 0 B stack, 0 internal CSA. |
