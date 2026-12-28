---
name: simos18-reversing
description: >-
  Reverse-engineering workflow for Continental Simos 18 / 18.10 (TC1791, e.g.
  SC800S50, SCGA050) using Ghidra, the GhidraMCP server, and OEM .a2l files.
  Use when locating functions, RAM/CAL addresses, flash caves, hook sites, or
  analyzing existing patches.
---

# Simos 18 / 18.10 Reverse-Engineering Workflow

## 1. Live Analysis with Ghidra & GhidraMCP

- **Project**: `ghidra/scoom-patch.gpr` (gitignored). Import any 3 MiB or 4 MiB Simos 18 / 18.10 stock binary with:
  ```bash
  ./ghidra/bootstrap.sh [firmware/stock/<target>.bin]
  ```
  Imports as `tricore:LE:32:default` at `0x80000000` and runs `ghidra/scripts/SetupSimos18MemoryMap.java` (splits `PFLASH1` to `0x80800000` and creates `0xA0xxxxxx` uncached mirrors automatically).
- **GhidraMCP (`ghidra` MCP server)**: When the target binary is open in CodeBrowser with GhidraMCP enabled, prefer MCP tools over manual disassembly:
  - Inspect: `get_program_info`, `decompile_function_by_address`, `disassemble_function`, `read_memory`, `search_functions_by_name`
  - Trace references: `get_xrefs_to`, `get_xrefs_from`, `get_function_calls`
  - Annotate: `rename_function_by_address`, `rename_data`, `set_decompiler_comment`, `set_disassembly_comment`

## 2. OEM `.a2l` Symbol & Calibration Lookup

- `reference/SC8S5031_C_OEM.a2l` (58 MiB) — Simos 18.1 (`SC8S500`, CAL at `0xA0800000`).
- `reference/SCGA0531_C_OEM.a2l` (67 MiB) — Simos 18.10 (`SCGA050`, CBOOT at `0x80800000`, CAL at `0xA0820000`).
- **Do not read whole `.a2l` files into context.** Query `MEASUREMENT` / `CHARACTERISTIC` / `FUNCTION` blocks with `rg`/`grep` or short Python scripts, then cross-check addresses in Ghidra (`get_xrefs_to` / `read_memory`) against the exact stock binary since OEM A2L versions can differ slightly in offsets.
- **NEVER run `re.S` (`DOTALL`) regexes like `/begin ... .*? <target> .*? /end` across `.a2l` files.** Because `.*?` crosses `/end` boundaries, missing or late targets cause catastrophic `O(N²)` backtracking across 58–67 MiB and hang Python at 100% CPU for 10+ minutes.
- **Fast `O(N)` lookup patterns**:
  - Shell: `rg -i -B 5 -A 20 "<addr_or_symbol>" reference/<file>.a2l`
  - Python (single/few targets): find the target first with `re.finditer(r"<target>", text, re.I)` or `str.find()`, then slice outward via `text.rfind("/begin ", 0, pos)` and `text.find("/end ", pos)`.
  - Python (batch lookups): split once (`text.split("/begin ")`) or index into a `dict` in a single pass.

## 3. Recording Verified Findings & Adding a New Variant

- Add verified RAM addresses and ASW helpers needed by patches under `src/simos18/src/targets/<target>.rs` (e.g. `s50.rs`, `a05.rs`) and export it from `targets/mod.rs`; keep caves and hook sites in `tricore/simos18_<target>.ld` and per-patch `patch.<target>.json`.
- Copy `tricore/simos18_template.ld` to `tricore/simos18_<target>.ld` with verified zero-filled `CODE_CAVE`, `CAL_CAVE`, and `PATCH_RAM`.
- **Safety rule**: Never assume a flash cave or DSPR/LMU RAM range is free—always confirm zero-filled flash in the target binary and zero xrefs in Ghidra before writing to it.
