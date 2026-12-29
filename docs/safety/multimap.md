# Safety Proof Dossier — `multimap` (Map Switching, Flex Fuel, & Quiet Rolling Antilag)

- **Source:** [src/patches/multimap/src/](../../src/patches/multimap/src/) (`lib.rs`, `cal.rs`, `nvm.rs`, `switch.rs`, `flex.rs`, `antilag.rs`, `tests.rs`)
- **Manifests:** [patch.s50.json](../../src/patches/multimap/patch.s50.json) · [patch.a05.json](../../src/patches/multimap/patch.a05.json)
- **Tracked Patches:** `patches/multimap.stp` (`0xe18bb339`) · `patches/multimap_a05.stp` (`0xbccedbd5`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`multimap` is the most complex patch in the repository: it combines 5-slot cruise-stalk map switching with NVM persistence, ethanol flex-fuel weighting across 5 channels (`put_sp`, `ign`, `lambda`, `mpi`, `ign_temp_pos_fac`), and quiet non-SCC rolling antilag (`tqi_sp_slow` PI throttle loop + crank-sync `iga_av` retard + `put_sp` pre-spool + optional lambda ceiling).

**Preserved OEM protections:**
- Active cruise control (`VLCSt_st_VW == 2`) is never interrupted while the map-select menu is open.
- Per-map `put_sp` ceilings clamp via `min(stock_put_sp, effective_map_put_sp)` so part-throttle requests and stock limits always govern.
- Rolling antilag is **disabled by default** on all 5 maps, uses retard-only ignition blending (`blend_u8_min_q8` never advances beyond stock), never raises `tqi_sp_slow` above stock (so pedal lift always cuts torque immediately), and never leans out `lambda` (`min(normal, ceiling)`).
- Cold-boot garbage in `(NOLOAD)` `.patch_ram` self-heals via `STATE_MAGIC` (`0x53434D4D`).
- Spare NVM slot `+40` bytes (`u16` index `20`) leaves stock NVM bytes `0..=39` completely untouched.
- Post-map-confirm button lockout (`button_lockout = 1`) prevents accidental RAL activation immediately after pressing `SET` to confirm a map.

## 2. Hook-Site & TriCore EABI Proof

Both targets install **20 hooks**: 3 `ptr32` (4-byte aligned NVM callbacks) and 17 `call` (2-byte aligned ASW hooks). All 20 symbols exist in `.sym`/`.disasm` and are verified collision-free against all other patches.

| Group | Count | `s50` Hook Addresses | `a05` Hook Addresses |
| :--- | :---: | :--- | :--- |
| NVM (`ptr32`: load/store/reset) | 3 | `0x8005F980`, `0x8005F984`, `0x8005F98C` | `0x80045B84`, `0x80045B88`, `0x80045B90` |
| Cruise & Tach (`call`) | 2 | `0x801DE5CA`, `0x808B0EF4` | `0x809343C2`, `0x80196BD2` |
| Flex / Map Lookups (`call`) | 8 | `0x80190178`, `0x8089B486`, `0x8089B4E8`, `0x800AE1BC`, `0x800AE1D2`, `0x800960D0`, `0x80096114`, `0x801C396A` | `0x808D66A0`, `0x8017F632`, `0x8017F694`, `0x8094E9B0`, `0x8094E9C6`, `0x80086550`, `0x80086594`, `0x80913C62` |
| Rolling Antilag (`call`) | 7 | `0x801E9B3C`, `0x801C61EC`, `0x800BC6F4`, `0x801C3BE6`, `0x808AA672`, `0x801AF48E`, `0x801FB5C2` | `0x80942B84`, `0x809168AC`, `0x80161FFC`, `0x80913EE2`, `0x8018FC62`, `0x808FB426`, `0x80991C66` |

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` | `.cal_cave` | `.patch_ram` (max `0x300` = 768 B) | Max Stack (budget 256 B) | Max CSA (budget 4) | Div (IR / TC) | Funcs | Recursion | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 6,228 B | 1,896 B | 60 B | 176 B | 2 | 21 / 5 | 28 | 0 (DAG) | 0 / 0 / 0 |
| `a05` | 6,248 B | 1,928 B | 60 B | 176 B | 2 | 21 / 5 | 28 | 0 (DAG) | 0 / 0 / 0 |

Per-entry worst-case stack and internal CSA call depth (identical on `s50` and `a05`):

| Entry Point | Own Stack | Worst-Case Stack | Internal CSA Depth | Calls |
| :--- | :---: | :---: | :---: | :---: |
| `scoom_mm_cruise_task` | 32 B | **176 B** | **2** | 3 |
| `scoom_mm_ign_lookup` | 16 B | 24 B | 1 | 5 |
| `scoom_mm_tach_display` | 8 B | 24 B | 2 | 2 |
| `scoom_mm_ign_temp_fac_lookup` | 8 B | 16 B | 1 | 2 |
| `scoom_mm_lambda_lookup` | 8 B | 16 B | 1 | 3 |
| `scoom_mm_mpi_lookup` | 8 B | 16 B | 1 | 3 |
| `scoom_mm_nvm_store` | 8 B | 16 B | 1 | 1 |
| `scoom_mm_put_sp_lookup` | 0 B | 16 B | 2 | 1 |
| `scoom_mm_ral_iga` | 8 B | 16 B | 1 | 2 |
| `scoom_mm_ral_tqsp` | 8 B | 16 B | 1 | 2 |
| `scoom_mm_nvm_reset` | 0 B | 8 B | 1 | 1 |
| `scoom_mm_ral_mil` | 0 B | 8 B | 1 | 2 |
| `scoom_mm_ral_mis_inh` | 0 B | 8 B | 1 | 2 |
| `scoom_mm_ral_thr_post` | 0 B | 8 B | 1 | 2 |
| `scoom_mm_nvm_load` | 0 B | 0 B | 1 | 1 |

- **Division audit:** 21 LLVM IR `udiv`/`sdiv`/`urem`/`srem` ops collapse to **5** TC1791 hardware divide instructions after LLVM constant-folding and GCC strength reduction. All variable divisors in `simos18::cal` (`span`, `ticks`) are explicitly guarded against zero (`if span == 0`, `if ticks == 0`).
- **Volatile calibration reads:** all flash-resident `CAL_CAVE` tables are read through `read_volatile` so LLVM fat-LTO cannot constant-fold default values that tuners edit in TunerPro `.xdf`.

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Verified `s50`/`a05` RAM descriptors match OEM A2Ls | `multimap::tests::target_ram_descriptors_match_s50_and_a05_oem_a2ls` |
| Packed binary layout of `MultiMapCal`/`MultiMapState` matches XDF | `multimap::tests::binary_layout_of_cal_and_state_is_packed_and_xdf_stable` |
| Cold-boot garbage RAM self-heals; stock NVM words `0..=19` untouched | `multimap::tests::cold_boot_garbage_ram_self_heals_and_nvm_persists_across_ignition_cycles` |
| **Exhaustive:** all `65,536` raw NVM halfwords sanitize to `active_map < map_count` & `pending_map < map_count` | `multimap::tests::proof_nvm_load_sanitizes_all_65536_raw_values` |
| Map menu open, nav, tach override, auto-commit, `SET` confirm | `multimap::tests::cruise_cancel_hold_navigates_maps_updates_tach_and_commits_on_timeout_or_set` |
| Active cruise (`VLCSt_st_VW == 2`) never interrupted by menu | `multimap::tests::active_vlc_cruise_control_is_not_interrupted_while_menu_open` |
| Flex weights interpolate & scale all channels; extreme adders saturate cleanly | `multimap::tests::flex_fuel_weights_interpolate_ethanol_content_and_scale_all_six_channels`, `flex_fuel_adders_saturate_cleanly_on_extreme_positive_and_negative_values` |
| **Exhaustive:** disabled or neutral flex adder is exact identity (`out == stock`) | `multimap::tests::proof_flex_neutral_or_disabled_is_exact_identity` |
| **Exhaustive:** `blend_ign_retard_q8 <= stock`, `apply_ral_put_sp <= map_ceil`, `apply_ral_lambda <= normal` | `multimap::tests::proof_ral_fail_safe_bounds` |
| **Interlock dominance:** every single active abort (brake, MT clutch, pedal lift, min/max speed, overspeed `>`, EGT `>=`, timeout `>=`, menu open, neutral gear, map RAL disabled) exits `RAL_PHASE_ACTIVE` | `multimap::tests::proof_ral_every_safety_interlock_dominates` |
| Post-map-confirm `SET` lockout prevents accidental RAL entry | `multimap::tests::ral_post_map_confirm_set_lockout_prevents_accidental_activation` |
| Mooned-torque bumpless entry, PI anti-windup, slew limits, WOT gate, release | `multimap::tests::ral_mooned_torque_max_boost_tune_bumpless_entry_pi_slew_wot_gate_and_crisp_release` |
| Shared math helpers: Q7/Q8 ramp termination (`0..=255`), offset codecs (`65,536` pairs), debouncer single-fire | `simos18::cal::fixed::tests::proof_*`, `u8_ops::tests::proof_*`, `u16_ops::tests::proof_*`, `state::tests::proof_*` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| **`lookup_1d_u16_volatile` `i32` intermediate range** | Signed overflow in `((y1 - y0) * pos) / span` if a table spans near `65,535` with a huge breakpoint gap | **Documented precondition:** `|y1 - y0| * pos <= i32::MAX` (`2,147,483,647`). Holds comfortably for all ECU RPM (`0..9000`), gear (`0..7`), and EGT tables; candidate future hardening is widening to `i64`/`u32` unsigned diff math (kept unchanged here to preserve tracked `.stp` bytes). |
| Overspeed threshold boundary | `rpm_n == target_rpm + overspeed_abort_rpm` stays active; aborts at `+ 1` | Implemented as strict `>` (`inp.rpm_n > overspeed_limit \|\| inp.rpm_n > max_rpm_hard`), verified in `proof_ral_every_safety_interlock_dominates`. |
| Uninitialized `.patch_ram` on cold boot | Garbage state / wrong map slot | `STATE_MAGIC` guard re-initializes state cleanly on first access. |
| Corrupted NVM spare halfword | Out-of-range map slot | Tagged `0xA500 \| slot` and validated `< map_count`; exhaustively proven over all `65,536` raw `u16` values. |
| Sustained RAL combustion heat / turbo load | Exhaust valve / turbine thermal stress | EGT abort (`>= max_egt_abort`), max duration timeout, mandatory cooldown, and rich lambda ceiling protect hardware; final limits remain tuner/on-car validated (see [Physical Test Inventory](../../README.md#physical-test-inventory)). |
| 176 B stack inside `scoom_mm_cruise_task` | Stack overflow if task stack headroom < 176 B | Well below the 256 B verifier budget, but **must be confirmed on physical hardware** under worst-case ISR nesting. |
