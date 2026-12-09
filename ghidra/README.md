# Ghidra Workspace

Reproducible Ghidra project setup for Continental Simos 18 (`5G0906259L__0002.bin`, Infineon TriCore TC1791).

## Bootstrap

Run from anywhere in the repo:

```bash
./ghidra/bootstrap.sh
```

This creates (or overwrites) `ghidra/scoom-patch.gpr` (gitignored), imports `firmware/stock/5G0906259L__0002.bin` as `tricore:LE:32:default` at `0x80000000`, runs `ghidra/scripts/SetupSimos18MemoryMap.java` as a pre-analysis script, runs full auto-analysis, and applies all version-controlled S50 labels/bookmarks via `ghidra/scripts/ApplySimos18S50Symbols.java`.

You can override the Ghidra path or target binary if needed:

```bash
GHIDRA_INSTALL_DIR=/path/to/ghidra_X.Y.Z_PUBLIC ./ghidra/bootstrap.sh [path/to/firmware.bin]
```

## Memory Map (`SetupSimos18MemoryMap.java`)

| Block | Address Range | Size | File Offset / Backing | Perms |
| :--- | :--- | :--- | :--- | :--- |
| `PFLASH0` | `0x80000000–0x801FFFFF` | 2 MiB | `0x000000–0x1FFFFF` (cached) | R/X |
| `PFLASH1` | `0x80800000–0x809FFFFF` | 2 MiB | `0x200000–0x3FFFFF` (cached, CAL/ASW) | R/X |
| `PFLASH0_UNCACHED` | `0xA0000000–0xA01FFFFF` | 2 MiB | Byte-mapped mirror of `PFLASH0` | R/X |
| `PFLASH1_UNCACHED` | `0xA0800000–0xA09FFFFF` | 2 MiB | Byte-mapped mirror of `PFLASH1` | R/X |
| `DFLASH` | `0xAF000000–0xAF07FFFF` | 512 KiB | Uninitialized | R/W |
| `LMU_RAM` | `0xB0000000–0xB000FFFF` | 64 KiB | Uninitialized | R/W |
| `PSPR` | `0xC0000000–0xC000FFFF` | 64 KiB | Uninitialized | R/W/X |
| `DSPR` | `0xD0000000–0xD003FFFF` | 256 KiB | Uninitialized | R/W |
| `SFR_LOW` | `0xF0000000–0xF03FFFFF` | 4 MiB | Uninitialized (volatile) | R/W |
| `SFR_HIGH` | `0xF7E00000–0xF8FFFFFF` | 18 MiB | Uninitialized (volatile) | R/W |

## Opening in Ghidra & Using GhidraMCP

1. Launch Ghidra and open `ghidra/scoom-patch.gpr`.
2. Double-click `5G0906259L__0002.bin` to open it in CodeBrowser.
3. With the GhidraMCP plugin enabled in CodeBrowser, MCP tools can inspect functions, decompilation, xrefs, and rename symbols directly.

## Inspecting Custom `.stp` Patches in Ghidra

Import any built Scoom Patch (`.stp`) into `/patched/` with full symbol labeling (`scoom_*` functions, `CAL_CAVE` structs) and hunk bookmarks:

```bash
./ghidra/bootstrap.sh patches/swg.stp
```

This injects `patches/swg.stp` into `build/swg/swg.bin`, imports it into `ghidra/scoom-patch.gpr -> /patched/swg.bin`, runs `ApplySimos18S50Symbols.java`, and runs `AnnotateStpPatch.java` (automatically attaching `build/swg/swg.sym` if present).
