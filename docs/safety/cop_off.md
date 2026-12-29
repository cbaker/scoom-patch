# Safety Proof Dossier — `cop_off` (Catalyst/GPF OHP Torque-Limit Bypass)

- **Source:** [src/patches/cop_off/src/lib.rs](../../src/patches/cop_off/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/cop_off/patch.s50.json) · [patch.a05.json](../../src/patches/cop_off/patch.a05.json)
- **Tracked Patches:** `patches/cop_off.stp` (`0x02afd1fb`) · `patches/cop_off_a05.stp` (`0x89bb2d49`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`cop_off` replaces the catalyst overheating prevention (`tqi_teg_max_cop`) and Simos 18.10 GPF (`tqi_teg_max_cop_pf_gsl`) inputs to the exhaust OHP torque coordinator (`tqi_max_ohp`) with `tqi_teg_max_tur` directly.

**Preserved OEM protections:**
- Turbine overheating torque limit (`tqi_teg_max_tur`) remains active and is passed through **unmodified across the full `u16` range**.
- Fuel-enrichment overheating protection (`lamb_ohp`) remains active.
- Earlier `lv_tqi_ohp` flag logic inside the coordinator runs untouched prior to the hook site.

## 2. Hook-Site & TriCore EABI Proof

| Target | Coordinator | Hook Site | Kind | Align | `tqi_teg_max_tur` | `tqi_max_ohp` |
| :--- | :--- | :--- | :---: | :---: | :--- | :--- |
| `s50` (`SC800S50`) | `0x801B1F00` | `0x801B1F14` | `j` | 2 B | `0xD0013458` | `0xD0013456` |
| `a05` (`SCGA050`) | `0x808FE60C` | `0x808FE62A` | `j` | 2 B | `0xB000AFAC` | `0xB000AFA8` |

- `verify_proofs.py --mode=elf` proves `scoom_cop_off_ohp_limit` is a **0-byte-stack leaf function** with **0 call instructions** ending in `ret`, so replacing the `ld.hu` with `j` preserves caller `%a11` and returns directly to the coordinator's caller.

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 24 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |
| `a05` | 24 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |

Verified `s50` disassembly (7 instructions):

```text
80131200 <scoom_cop_off_ohp_limit>:
80131200: 91 10 00 2d  movh.a %a2,53249
80131204: d9 22 58 13  lea    %a2,[%a2]13400 ; 0xD0013458 (tqi_teg_max_tur)
80131208: b9 22 00 00  ld.hu  %d2,[%a2]0
8013120c: 91 10 00 2d  movh.a %a2,53249
80131210: d9 22 56 13  lea    %a2,[%a2]13398 ; 0xD0013456 (tqi_max_ohp)
80131214: b4 22        st.h   [%a2],%d2
80131216: 00 90        ret
```

On `a05`, the identical instruction sequence targets `0xB000AFAC` -> `0xB000AFA8`.

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Verified `s50`/`a05` A2L RAM addresses match | `cop_off::tests::target_ohp_addresses_match_verified_a2l_symbols` |
| Boundary mock read/write passes `tqi_teg_max_tur` to `tqi_max_ohp` | `cop_off::tests::passes_through_turbine_ohp_limit_across_boundaries` |
| Exhaustive identity over all `65,536` `u16` values (`0..=65535`) | `cop_off::tests::proof_turbine_ohp_limit_preserved_exhaustive` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| Catalyst or GPF overheating on stock exhaust hardware | Thermal damage to catalyst/GPF substrate | **Intentional calibration responsibility.** `cop_off` removes catalyst/GPF torque clamping only; use on suitable high-flow/race hardware with proper EGT/AFR tuning. |
| Turbine overheating | Excessive turbine-inlet temperature | Factory `tqi_teg_max_tur` and `lamb_ohp` protections stay active. |
| Mid-function branch / register clobber | Coordinator corruption | Single-caller leaf coordinator with no stack adjustment; `scoom_cop_off_ohp_limit` uses only caller-saved `%a2`/`%d2` and preserves `%a11`. |
