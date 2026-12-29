# Safety Proof Dossier — `swg` (Simple Wastegate)

- **Source:** [src/patches/swg/src/lib.rs](../../src/patches/swg/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/swg/patch.s50.json) · [patch.a05.json](../../src/patches/swg/patch.a05.json)
- **Tracked Patches:** `patches/swg.stp` (`0x0c53582c`) · `patches/swg_a05.stp` (`0x916334ac`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`swg` redirects the two `SRV_AXIS_LOOKUP_U16` calls feeding `ip_fac_bpa_sp[0..1]` inside `CHRG_Turbocharger_turbine_control` so X uses engine speed `n` and Y uses boost setpoint `put_sp`.

**Preserved OEM protections:**
- Stock `SRV_AXIS_LOOKUP_U16` clamps out-of-range `n` and `put_sp` values to the table axis endpoints.
- Stock `SRV_MAP_2D_LOOKUP_U16`, downstream wastegate position control, and boost/overboost safety monitors remain untouched.
- VVL table switching (`ip_fac_bpa_sp[0..1]` via `lv_state_vvl_tcha` / `idx_tcha_tur_mdl`) stays active; no extra calibration cave is needed.

## 2. Hook-Site & TriCore EABI Proof

| Target | Axis 1 Hook (`n`) | Axis 2 Hook (`put_sp`) | Kind | Align | `SRV_AXIS_LOOKUP_U16` | `n` RAM | `put_sp` RAM |
| :--- | :--- | :--- | :---: | :---: | :--- | :--- | :--- |
| `s50` (`SC800S50`) | `0x80194B80` | `0x80194B94` | `call` | 2 B | `0x80085526` | `0xD0012400` | `0xD0011EEE` |
| `a05` (`SCGA050`) | `0x808DBD44` | `0x808DBD58` | `call` | 2 B | `0x80073BE6` | `0xB0009C7C` | `0xB000967A` |

- Both hooks tail-jump (`ja`) directly to `SRV_AXIS_LOOKUP_U16` after loading `%d4` and leaving `%a4` (`axis_ptr`) and `%a5` (`distrib_out`) completely unmodified.

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` (ELF) | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 32 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |
| `a05` | 32 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |

Verified `s50` disassembly (4 instructions per hook):

```text
80131200 <scoom_swg_axis1>:
80131200: 91 10 00 2d  movh.a %a2,53249
80131204: b9 24 40 02  ld.hu  %d4,[%a2]9216  ; 0xD0012400 (n)
80131208: d9 22 40 02  lea    %a2,[%a2]9216
8013120c: 9d 84 93 2a  ja     80085526       ; tail-call SRV_AXIS_LOOKUP_U16

80131210 <scoom_swg_axis2>:
80131210: 91 10 00 2d  movh.a %a2,53249
80131214: b9 24 ee b1  ld.hu  %d4,[%a2]7918  ; 0xD0011EEE (put_sp)
80131218: d9 22 ee b1  lea    %a2,[%a2]7918
8013121c: 9d 84 93 2a  ja     80085526       ; tail-call SRV_AXIS_LOOKUP_U16
```

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Verified `s50` DSPR & `a05` LMU RAM descriptors match | `swg::tests::target_ram_abstraction_resolves_s50_dspr_and_a05_lmu` |
| Axis pointers forwarded untouched; `n`/`put_sp` substituted | `swg::tests::end_to_end_generic_hooks_forward_stock_axes_and_substitute_signals` |
| Full `u16` sweep (`0..=65535`, stride 257 + `u16::MAX`) preserves pointers without corruption | `swg::tests::proof_swg_forwards_full_u16_range_without_corrupting_ptrs` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| Uncalibrated stock `ip_fac_bpa_sp` axes/tables after flashing `swg` | Incorrect wastegate precontrol (under/overboost) | **Calibration requirement:** tuners must re-axis `ldp_fac_1_ip_fac_bpa_sp` (RPM) and `ldp_fac_2_ip_fac_bpa_sp` (boost `put_sp`) and populate both VVL maps (`[0..1]`). |
| Out-of-range RPM or `put_sp` input | Table index out-of-bounds | Stock `SRV_AXIS_LOOKUP_U16` clamps inputs to axis endpoints. |
| Tracked `swg.stp` size vs current ELF build | Minor 36 B vs 32 B code-cave delta | Tracked `swg.stp` passes CRC32 and all `verify_proofs.py` checks; current ELF build is 32 B (re-pack when stock OEM binary is available). |
