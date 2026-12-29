#!/usr/bin/env python3
"""Static safety verifier for scoom-patch LLVM IR, TriCore ELF/disassembly, manifests, and .stp v2 files.

Enforces safety proof properties P1-P5 across Simos 18.1 (S50 / SC800S50) and
Simos 18.10 (A05 / SCGA050):
  - IR mode  (--mode=ir):  panic/trap-free, no floating-point, no non-llvm.* external
                           declares, no dynamic alloca, division-instruction audit.
  - ELF mode (--mode=elf): .data/.sdata == 0, .patch_ram within manifest budget,
                           no forbidden privileged/trap TC1791 opcodes, zero recursion (DAG),
                           per-entry worst-case stack & internal CSA call-depth budgets,
                           hook symbol presence, alignment, and `kind: "j"` leaf-%a11 invariants.
  - STP mode (--mode=stp): manifest patch_ram blacklist (SimosTools/VW_Flash HSL RAM),
                           zero cross-patch hook collisions per target, tracked .stp v2 CRC32,
                           SBOOT exclusion, partition signature trailer exclusion, and
                           CBOOT exclusivity/pinning for `cbrick`.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import subprocess
import sys
from dataclasses import asdict, dataclass, field
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent

ALL_PATCHES = ("cbrick", "cop_off", "free_sap", "hsl", "immo_off", "multimap", "sewg", "swg")
ALL_TARGETS = ("s50", "a05")

# Max allowed IR div/rem instructions (0 = strictly division-free).
IR_DIV_BUDGET: dict[str, int | None] = {
    "cbrick": 0,
    "cop_off": 0,
    "free_sap": 0,
    "hsl": 0,
    "immo_off": 0,
    "sewg": 1,
    "swg": 0,
    "multimap": None,  # Audited and reported; guarded by span/ticks checks.
}

# Max allowed TriCore stack bytes and internal CSA call depth per entry point.
STACK_BUDGET: dict[str, int] = {
    "cbrick": 0,
    "cop_off": 0,
    "free_sap": 0,
    "hsl": 0,
    "immo_off": 0,
    "sewg": 0,
    "swg": 0,
    "multimap": 256,
}
CSA_DEPTH_BUDGET: dict[str, int] = {
    "cbrick": 0,
    "cop_off": 0,
    "free_sap": 0,
    "hsl": 0,
    "immo_off": 0,
    "sewg": 0,
    "swg": 0,
    "multimap": 4,
}

# Reserved RAM windows (SimosTools / VW_Flash HSL descriptor lists).
RESERVED_RAM_REGIONS: tuple[tuple[str, int, int], ...] = (
    ("SIMOSTOOLS_VW_FLASH_HSL", 0xB001_E700, 0xB001_FF00),
    ("SIMOSTOOLS_VW_FLASH_HSL_CACHED", 0x9001_E700, 0x9001_FF00),
)

# SBOOT is forbidden for all patches on both targets.
SBOOT_RANGE = (0x8000_0000, 0x8001_C000)

# CBOOT ranges per target (only `cbrick` may place hunks inside CBOOT, and must be CODE=pinned).
CBOOT_RANGE: dict[str, tuple[int, int]] = {
    "s50": (0x8001_C000, 0x8004_0000),
    "a05": (0x8080_0000, 0x8082_0000),
}

# Partition signature trailer guards per target (0x600 bytes at end of each partition).
TRAILER_RANGES: dict[str, tuple[tuple[int, int], ...]] = {
    "s50": (
        (0x8003_FA00, 0x8004_0000),
        (0x8013_FA00, 0x8014_0000),
        (0x801F_FA00, 0x8020_0000),
        (0x8087_FA00, 0x8088_0000),
        (0x808F_FA00, 0x8090_0000),
    ),
    "a05": (
        (0x800F_FA00, 0x8010_0000),
        (0x801F_FA00, 0x8020_0000),
        (0x8081_FA00, 0x8082_0000),
        (0x808B_FA00, 0x808C_0000),
        (0x809F_FA00, 0x80A0_0000),
    ),
}

# Regexes for LLVM IR analysis.
RE_IR_PANIC_CALL = re.compile(
    r"\b(?:call|invoke)\b[^\n]*@(?:[^\s(]*(?:panic|unwrap_failed|expect_failed|slice_index|abort)|llvm\.trap|llvm\.debugtrap)\b",
    re.IGNORECASE,
)
RE_IR_UNREACHABLE = re.compile(r"^\s+unreachable\b")
RE_IR_FP_OP = re.compile(
    r"^\s+(?:%[^\s=]+\s*=\s*)?(?:fadd|fsub|fmul|fdiv|frem|fcmp|sitofp|uitofp|fptosi|fptoui)\b"
)
RE_IR_DECLARE = re.compile(r"^declare\b.*?@([^\s(]+)")
RE_IR_DYN_ALLOCA = re.compile(r"\balloca\b[^;\n]*,\s*i\d+\s+%")
RE_IR_DIV_OP = re.compile(r"^\s+(?:%[^\s=]+\s*=\s*)?(?:udiv|sdiv|urem|srem)\b")

# Regexes for TriCore disassembly analysis.
RE_FORBIDDEN_OPCODE = re.compile(
    r"\t(?:debug|trapv|trapsv|syscall|disable|enable|mtcr|mfcr|rfe|rstv|bisr|wait|isync|dsync)\b"
)
RE_SECTION_ROW = re.compile(
    r"^\s*\d+\s+(\S+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)"
)
RE_FUNC_HDR = re.compile(r"^([0-9a-fA-F]+)\s+<([^>]+)>:$")
RE_SUB_SP = re.compile(r"\tsub\.a\s+%sp,(\d+)")
RE_LEA_NEG_SP = re.compile(r"\tlea\s+%sp,\[%sp\]-(\d+)")
RE_INSN_BRANCH = re.compile(r"\t(call|fcall|calla|calli|j|ja|ji)\s+(.*)")
RE_BRANCH_TARGET_SYM = re.compile(r"<([^>+]+)(?:\+0x[0-9a-fA-F]+)?>")
RE_BRANCH_RET = re.compile(r"\tret\b")
RE_DIV_INSN = re.compile(r"\t(?:dvinit|dvstep|dvadj|div\.|rem\.)")


@dataclass
class CheckResult:
    kind: str
    patch: str
    target: str
    ok: bool
    metrics: dict[str, Any] = field(default_factory=dict)
    errors: list[str] = field(default_factory=list)


def parse_int(val: Any) -> int:
    if isinstance(val, int):
        return val
    return int(str(val), 0)


def ranges_overlap(a_start: int, a_end: int, b_start: int, b_end: int) -> bool:
    return a_start < b_end and a_end > b_start


def stp_binary_cmd() -> list[str]:
    release_bin = REPO_ROOT / "target" / "release" / "stp"
    if release_bin.is_file():
        return [str(release_bin)]
    return ["cargo", "run", "--quiet", "--release", "-p", "stp", "--"]


def verify_ir(patch: str, target: str, ll_path: pathlib.Path) -> CheckResult:
    res = CheckResult(kind="ir", patch=patch, target=target, ok=True)
    if not ll_path.is_file():
        res.ok = False
        res.errors.append(f"missing LLVM IR file: {ll_path}")
        return res

    lines = ll_path.read_text(encoding="utf-8", errors="replace").splitlines()
    panic_calls = 0
    unreachables = 0
    fp_ops = 0
    bad_declares: list[str] = []
    dyn_allocas = 0
    div_ops = 0

    for idx, line in enumerate(lines, start=1):
        stripped = line.split(";", 1)[0]
        if RE_IR_PANIC_CALL.search(stripped):
            panic_calls += 1
            res.errors.append(f"{ll_path.name}:{idx}: forbidden panic/trap call: {stripped.strip()}")
        if RE_IR_UNREACHABLE.search(stripped):
            unreachables += 1
            res.errors.append(f"{ll_path.name}:{idx}: forbidden unreachable terminator")
        if RE_IR_FP_OP.search(stripped):
            fp_ops += 1
            res.errors.append(f"{ll_path.name}:{idx}: forbidden floating-point op: {stripped.strip()}")
        m_decl = RE_IR_DECLARE.match(stripped)
        if m_decl:
            sym = m_decl.group(1).strip('"')
            if not sym.startswith("llvm."):
                bad_declares.append(sym)
                res.errors.append(f"{ll_path.name}:{idx}: non-llvm external declare: @{sym}")
        if RE_IR_DYN_ALLOCA.search(stripped):
            dyn_allocas += 1
            res.errors.append(f"{ll_path.name}:{idx}: dynamic alloca: {stripped.strip()}")
        if RE_IR_DIV_OP.search(stripped):
            div_ops += 1

    budget = IR_DIV_BUDGET.get(patch)
    if budget is not None and div_ops > budget:
        res.errors.append(f"{ll_path.name}: div/rem op count {div_ops} exceeds budget {budget}")

    res.metrics = {
        "panic_calls": panic_calls,
        "unreachables": unreachables,
        "fp_ops": fp_ops,
        "non_llvm_declares": len(bad_declares),
        "dyn_allocas": dyn_allocas,
        "div_ops": div_ops,
    }
    res.ok = not res.errors
    return res


def parse_sym_file(sym_path: pathlib.Path) -> dict[str, int]:
    syms: dict[str, int] = {}
    if not sym_path.is_file():
        return syms
    for line in sym_path.read_text(encoding="utf-8", errors="replace").splitlines():
        parts = line.split()
        if len(parts) >= 3:
            try:
                syms[parts[2]] = int(parts[0], 16)
            except ValueError:
                continue
    return syms


def verify_elf(
    patch: str,
    target: str,
    disasm_path: pathlib.Path,
    sym_path: pathlib.Path,
    manifest_path: pathlib.Path,
) -> CheckResult:
    res = CheckResult(kind="elf", patch=patch, target=target, ok=True)
    if not disasm_path.is_file():
        res.ok = False
        res.errors.append(f"missing disassembly file: {disasm_path}")
        return res
    if not sym_path.is_file():
        res.ok = False
        res.errors.append(f"missing symbol file: {sym_path}")
        return res
    if not manifest_path.is_file():
        res.ok = False
        res.errors.append(f"missing manifest file: {manifest_path}")
        return res

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    sym_map = parse_sym_file(sym_path)
    lines = disasm_path.read_text(encoding="utf-8", errors="replace").splitlines()

    sections: dict[str, int] = {}
    in_disasm = False
    cur_fn: str | None = None
    funcs: dict[str, dict[str, Any]] = {}
    forbidden_opcodes = 0
    div_insns = 0

    for idx, line in enumerate(lines, start=1):
        if line.startswith("Disassembly of section"):
            in_disasm = True
            continue
        if not in_disasm:
            m_sec = RE_SECTION_ROW.match(line)
            if m_sec:
                sections[m_sec.group(1)] = int(m_sec.group(2), 16)
            continue

        m_fn = RE_FUNC_HDR.match(line)
        if m_fn:
            name = m_fn.group(2)
            if name.endswith("_end"):
                cur_fn = None
                continue
            cur_fn = name
            funcs[name] = {
                "addr": int(m_fn.group(1), 16),
                "stack": 0,
                "has_ret": False,
                "calls_any": 0,
                "indirect_calls": 0,
                "indirect_jumps": 0,
                "edges": [],  # list of (target_name, csa_weight)
            }
            continue

        if RE_FORBIDDEN_OPCODE.search(line):
            forbidden_opcodes += 1
            res.errors.append(f"{disasm_path.name}:{idx}: forbidden TC1791 opcode: {line.strip()}")
        if RE_DIV_INSN.search(line):
            div_insns += 1

        if cur_fn is None:
            continue
        fn = funcs[cur_fn]

        m_sub = RE_SUB_SP.search(line)
        if m_sub:
            fn["stack"] = max(fn["stack"], int(m_sub.group(1)))
        m_lea = RE_LEA_NEG_SP.search(line)
        if m_lea:
            fn["stack"] = max(fn["stack"], int(m_lea.group(1)))
        if RE_BRANCH_RET.search(line):
            fn["has_ret"] = True

        m_br = RE_INSN_BRANCH.search(line)
        if m_br:
            op, rest = m_br.group(1), m_br.group(2)
            if op in ("call", "fcall", "calla", "calli"):
                fn["calls_any"] += 1
            if op == "calli":
                fn["indirect_calls"] += 1
            elif op == "ji":
                fn["indirect_jumps"] += 1
            m_sym = RE_BRANCH_TARGET_SYM.search(rest)
            target_sym = m_sym.group(1) if m_sym else None
            if op in ("call", "fcall") and target_sym and target_sym != cur_fn:
                fn["edges"].append((target_sym, 1))
            elif op == "j" and target_sym and target_sym != cur_fn:
                fn["edges"].append((target_sym, 0))

    # Section checks
    for sec_name in (".data", ".sdata"):
        sec_size = sections.get(sec_name, 0)
        if sec_size != 0:
            res.errors.append(f"{sec_name} must be empty (0 B), found {sec_size} B")

    text_size = sections.get(".text", 0)
    cal_size = sections.get(".cal_cave", 0)
    ram_size = sections.get(".patch_ram", 0)

    ram_spec = manifest.get("patch_ram")
    if ram_spec:
        max_ram = parse_int(ram_spec["max_size"])
        if ram_size > max_ram:
            res.errors.append(f".patch_ram size {ram_size} B exceeds manifest max_size {max_ram} B")
    elif ram_size != 0:
        res.errors.append(f".patch_ram size is {ram_size} B but manifest declares no patch_ram")

    # Cycle detection (DAG) + worst-case stack & internal CSA depth
    color: dict[str, int] = {}  # 0=unvisited, 1=visiting, 2=done
    cycle_found: list[str] = []

    def dfs_cycle(name: str, stack_path: list[str]) -> None:
        color[name] = 1
        for callee, _ in funcs[name]["edges"]:
            if callee not in funcs:
                continue
            st = color.get(callee, 0)
            if st == 1:
                cycle_found.append(" -> ".join(stack_path + [callee]))
            elif st == 0:
                dfs_cycle(callee, stack_path + [callee])
        color[name] = 2

    for fn_name in funcs:
        if color.get(fn_name, 0) == 0:
            dfs_cycle(fn_name, [fn_name])

    for cyc in cycle_found:
        res.errors.append(f"recursion cycle detected: {cyc}")

    memo_stack: dict[str, int] = {}
    memo_csa: dict[str, int] = {}

    def worst_stack(name: str) -> int:
        if name in memo_stack:
            return memo_stack[name]
        best = funcs[name]["stack"]
        for callee, _ in funcs[name]["edges"]:
            if callee in funcs and not cycle_found:
                best = max(best, funcs[name]["stack"] + worst_stack(callee))
        memo_stack[name] = best
        return best

    def worst_csa(name: str) -> int:
        if name in memo_csa:
            return memo_csa[name]
        best = 0
        for callee, w in funcs[name]["edges"]:
            if callee in funcs and not cycle_found:
                best = max(best, w + worst_csa(callee))
        memo_csa[name] = best
        return best

    entry_metrics: dict[str, dict[str, int]] = {}
    max_stack_all = 0
    max_csa_all = 0

    for hook in manifest.get("hooks", []):
        if not hook.get("enabled", True):
            continue
        tsym = hook["target_symbol"]
        kind = hook["kind"]
        addr = parse_int(hook["address"])

        if kind in ("call", "j") and (addr % 2) != 0:
            res.errors.append(f"hook 0x{addr:08X} ({kind}) is not 2-byte aligned")
        if kind == "ptr32" and (addr % 4) != 0:
            res.errors.append(f"hook 0x{addr:08X} (ptr32) is not 4-byte aligned")

        if tsym not in sym_map:
            res.errors.append(f"hook target symbol '{tsym}' missing from {sym_path.name}")
        if tsym not in funcs:
            res.errors.append(f"hook target symbol '{tsym}' missing from {disasm_path.name}")
            continue

        f = funcs[tsym]
        ws = worst_stack(tsym)
        wc = worst_csa(tsym)
        max_stack_all = max(max_stack_all, ws)
        max_csa_all = max(max_csa_all, wc)
        entry_metrics[tsym] = {
            "own_stack": f["stack"],
            "worst_stack": ws,
            "worst_csa_depth": wc,
            "calls_any": f["calls_any"],
        }

        if kind == "j":
            if f["stack"] != 0:
                res.errors.append(
                    f"j-hook target '{tsym}' adjusts stack ({f['stack']} B); must be 0 B"
                )
            if f["calls_any"] != 0:
                res.errors.append(
                    f"j-hook target '{tsym}' contains call instruction(s); must be leaf to preserve %a11"
                )
            if not f["has_ret"]:
                res.errors.append(f"j-hook target '{tsym}' missing ret instruction")

    stack_budget = STACK_BUDGET.get(patch)
    if stack_budget is not None and max_stack_all > stack_budget:
        res.errors.append(
            f"worst-case stack {max_stack_all} B exceeds budget {stack_budget} B"
        )
    csa_budget = CSA_DEPTH_BUDGET.get(patch)
    if csa_budget is not None and max_csa_all > csa_budget:
        res.errors.append(
            f"worst-case internal CSA depth {max_csa_all} exceeds budget {csa_budget}"
        )

    res.metrics = {
        "text_bytes": text_size,
        "cal_bytes": cal_size,
        "ram_bytes": ram_size,
        "max_stack_bytes": max_stack_all,
        "max_csa_depth": max_csa_all,
        "forbidden_opcodes": forbidden_opcodes,
        "div_insns": div_insns,
        "recursion_cycles": len(cycle_found),
        "func_count": len(funcs),
        "entries": entry_metrics,
    }
    res.ok = not res.errors
    return res


def stp_path_for(patch: str, target: str, stp_dir: pathlib.Path) -> pathlib.Path:
    suffix = "" if target == "s50" else f"_{target}"
    return stp_dir / f"{patch}{suffix}.stp"


def verify_orig_bytes_hex(raw: Any) -> str | None:
    if not isinstance(raw, str):
        return "must be a hex string"
    cleaned = "".join(raw.split())
    if cleaned.lower().startswith("0x"):
        cleaned = cleaned[2:]
    if len(cleaned) != 8:
        return f"must be 4 bytes (8 hex chars), got {raw!r}"
    try:
        bytes.fromhex(cleaned)
    except ValueError:
        return f"contains invalid hex digits: {raw!r}"
    return None


def verify_manifests(targets: list[str]) -> list[CheckResult]:
    results: list[CheckResult] = []
    # Cross-patch hook collision, orig_bytes, & manifest patch_ram check per target.
    for target in targets:
        seen_hooks: dict[int, str] = {}
        collision_errors: list[str] = []
        ram_errors: list[str] = []
        orig_errors: list[str] = []

        for patch in ALL_PATCHES:
            manifest_path = REPO_ROOT / "src" / "patches" / patch / f"patch.{target}.json"
            if not manifest_path.is_file():
                ram_errors.append(f"missing manifest: {manifest_path}")
                continue
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            ram_spec = manifest.get("patch_ram")
            if ram_spec:
                start = parse_int(ram_spec["address"])
                size = parse_int(ram_spec["max_size"])
                end = start + size
                if end > 0x1_0000_0000:
                    ram_errors.append(
                        f"{patch}/{target}: patch_ram 0x{start:08X}+0x{size:X} overflows u32"
                    )
                for rname, rstart, rend in RESERVED_RAM_REGIONS:
                    if ranges_overlap(start, end, rstart, rend):
                        ram_errors.append(
                            f"{patch}/{target}: patch_ram 0x{start:08X}..0x{end:08X} overlaps {rname} (0x{rstart:08X}..0x{rend:08X})"
                        )

            for hook in manifest.get("hooks", []):
                if not hook.get("enabled", True):
                    continue
                addr = parse_int(hook["address"])
                if addr in seen_hooks:
                    collision_errors.append(
                        f"{target}: hook collision at 0x{addr:08X} between {seen_hooks[addr]} and {patch}"
                    )
                else:
                    seen_hooks[addr] = patch

                orig_bytes = hook.get("orig_bytes")
                if orig_bytes is None:
                    orig_errors.append(
                        f"{patch}/{target}: hook 0x{addr:08X} missing required orig_bytes"
                    )
                else:
                    err = verify_orig_bytes_hex(orig_bytes)
                    if err:
                        orig_errors.append(
                            f"{patch}/{target}: hook 0x{addr:08X} orig_bytes {err}"
                        )

        results.append(
            CheckResult(
                kind="manifest",
                patch="all",
                target=target,
                ok=not (collision_errors or ram_errors or orig_errors),
                metrics={
                    "total_hooks": len(seen_hooks),
                    "collisions": len(collision_errors),
                    "orig_bytes_errors": len(orig_errors),
                },
                errors=ram_errors + collision_errors + orig_errors,
            )
        )

    return results


def verify_stp_files(
    patches: list[str], targets: list[str], stp_dir: pathlib.Path
) -> list[CheckResult]:
    results: list[CheckResult] = []
    cmd_prefix = stp_binary_cmd()

    # Individual .stp v2 binary checks.
    re_hunk = re.compile(
        r"^\s*\d+\s+0x([0-9a-fA-F]+)\s+0x([0-9a-fA-F]+)\s+\S+\s+(\d+)\s+(\S+)"
    )
    re_crc = re.compile(r"CRC32:\s+(0x[0-9a-fA-F]+)\s+\(OK\)")
    re_fmt = re.compile(r"Format:\s+Scoom Patch \(\.stp\) v2\b")
    re_reloc = re.compile(r"Relocatable:\s+yes\s+\(CODE=([^,]+),\s*CAL=([^,]+),\s*(\d+)\s*reloc")

    for target in targets:
        cboot_lo, cboot_hi = CBOOT_RANGE[target]
        trailers = TRAILER_RANGES[target]

        for patch in patches:
            p_path = stp_path_for(patch, target, stp_dir)
            res = CheckResult(kind="stp", patch=patch, target=target, ok=True)
            if not p_path.is_file():
                res.ok = False
                res.errors.append(f"missing .stp file: {p_path}")
                results.append(res)
                continue

            proc = subprocess.run(
                [*cmd_prefix, "inspect", str(p_path)],
                cwd=REPO_ROOT,
                capture_output=True,
                text=True,
                check=False,
            )
            if proc.returncode != 0:
                res.ok = False
                res.errors.append(f"stp inspect failed ({proc.returncode}): {proc.stderr.strip()}")
                results.append(res)
                continue

            out = proc.stdout
            if not re_fmt.search(out):
                res.errors.append(f"{p_path.name}: not Scoom Patch (.stp) v2")
            m_crc = re_crc.search(out)
            if not m_crc:
                res.errors.append(f"{p_path.name}: CRC32 check failed or missing")
            m_rel = re_reloc.search(out)
            code_policy = m_rel.group(1) if m_rel else "unknown"
            cal_policy = m_rel.group(2) if m_rel else "unknown"
            reloc_count = int(m_rel.group(3)) if m_rel else 0

            hunks = 0
            total_bytes = 0
            code_bytes = 0
            cal_bytes = 0
            for line in out.splitlines():
                mh = re_hunk.match(line)
                if not mh:
                    continue
                addr = int(mh.group(2), 16)
                length = int(mh.group(3))
                hkind = mh.group(4)
                end = addr + length
                hunks += 1
                total_bytes += length
                if hkind == "code-cave":
                    code_bytes += length
                elif hkind == "cal-cave":
                    cal_bytes += length

                if ranges_overlap(addr, end, SBOOT_RANGE[0], SBOOT_RANGE[1]):
                    res.errors.append(
                        f"{p_path.name}: hunk 0x{addr:08X}..0x{end:08X} overlaps SBOOT"
                    )
                for tlo, thi in trailers:
                    if ranges_overlap(addr, end, tlo, thi):
                        res.errors.append(
                            f"{p_path.name}: hunk 0x{addr:08X}..0x{end:08X} overlaps signature trailer 0x{tlo:08X}..0x{thi:08X}"
                        )
                if ranges_overlap(addr, end, cboot_lo, cboot_hi) and patch != "cbrick":
                    res.errors.append(
                        f"{p_path.name}: hunk 0x{addr:08X}..0x{end:08X} enters CBOOT (reserved for cbrick)"
                    )

            if patch == "cbrick" and code_policy != "pinned":
                res.errors.append(
                    f"{p_path.name}: cbrick must have CODE=pinned in CBOOT, got CODE={code_policy}"
                )

            res.metrics = {
                "file": p_path.name,
                "crc32": m_crc.group(1) if m_crc else None,
                "code_policy": code_policy,
                "cal_policy": cal_policy,
                "relocs": reloc_count,
                "hunks": hunks,
                "total_bytes": total_bytes,
                "code_cave_bytes": code_bytes,
                "cal_cave_bytes": cal_bytes,
            }
            res.ok = not res.errors
            results.append(res)

    return results


def format_markdown(results: list[CheckResult]) -> str:
    lines = [
        "| Check | Patch | Target | Status | Details |",
        "| :--- | :--- | :--- | :--- | :--- |",
    ]
    for r in results:
        status = "PASS" if r.ok else "FAIL"
        m = r.metrics
        if r.kind == "ir":
            detail = (
                f"panics={m.get('panic_calls')}, unreach={m.get('unreachables')}, "
                f"fp={m.get('fp_ops')}, dyn_alloca={m.get('dyn_allocas')}, div={m.get('div_ops')}"
            )
        elif r.kind == "elf":
            detail = (
                f".text={m.get('text_bytes')}B, .cal={m.get('cal_bytes')}B, "
                f".ram={m.get('ram_bytes')}B, stack={m.get('max_stack_bytes')}B, "
                f"csa={m.get('max_csa_depth')}, div={m.get('div_insns')}"
            )
        elif r.kind == "stp":
            detail = (
                f"{m.get('file')} crc={m.get('crc32')}, code={m.get('code_cave_bytes')}B "
                f"({m.get('code_policy')}), cal={m.get('cal_cave_bytes')}B, hunks={m.get('hunks')}"
            )
        else:
            detail = (
                f"hooks={m.get('total_hooks')}, collisions={m.get('collisions')}, "
                f"orig_bytes_errors={m.get('orig_bytes_errors')}"
            )
        if r.errors:
            detail += " — " + "; ".join(r.errors)
        lines.append(f"| `{r.kind}` | `{r.patch}` | `{r.target}` | **{status}** | {detail} |")
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description="Verify scoom-patch static safety proofs.")
    parser.add_argument(
        "--mode",
        choices=(
            "ir",
            "manifest",
            "stp",
            "ir-and-manifest",
            "ir-and-stp",
            "elf",
            "all",
        ),
        default="ir-and-manifest",
        help="Verification mode to run.",
    )
    parser.add_argument(
        "--stp-dir",
        type=pathlib.Path,
        default=REPO_ROOT / "patches",
        help="Directory containing built .stp files (default: patches/).",
    )
    parser.add_argument(
        "--patch",
        action="append",
        choices=ALL_PATCHES,
        help="Patch crate to verify (repeatable; defaults to all 8).",
    )
    parser.add_argument(
        "--target",
        choices=ALL_TARGETS,
        help="ECU target to verify (defaults to both s50 and a05).",
    )
    parser.add_argument("--ll", type=pathlib.Path, help="Override LLVM IR (.ll) path.")
    parser.add_argument("--elf", type=pathlib.Path, help="Override ELF path (unused; paired with --disasm/--sym).")
    parser.add_argument("--disasm", type=pathlib.Path, help="Override disassembly (.disasm) path.")
    parser.add_argument("--sym", type=pathlib.Path, help="Override symbol (.sym) path.")
    parser.add_argument("--json", action="store_true", help="Emit JSON report.")
    parser.add_argument("--markdown", action="store_true", help="Emit Markdown table report.")
    args = parser.parse_args()

    patches = args.patch if args.patch else list(ALL_PATCHES)
    targets = [args.target] if args.target else list(ALL_TARGETS)

    results: list[CheckResult] = []
    if args.mode in ("ir", "ir-and-manifest", "ir-and-stp", "all"):
        for patch in patches:
            ll_path = args.ll or (REPO_ROOT / "build" / patch / f"{patch}.ll")
            for target in targets:
                results.append(verify_ir(patch, target, ll_path))

    if args.mode in ("elf", "all"):
        for patch in patches:
            disasm_path = args.disasm or (REPO_ROOT / "build" / patch / f"{patch}.disasm")
            sym_path = args.sym or (REPO_ROOT / "build" / patch / f"{patch}.sym")
            for target in targets:
                manifest_path = REPO_ROOT / "src" / "patches" / patch / f"patch.{target}.json"
                results.append(verify_elf(patch, target, disasm_path, sym_path, manifest_path))

    if args.mode in ("manifest", "ir-and-manifest", "stp", "ir-and-stp", "all"):
        results.extend(verify_manifests(targets))

    if args.mode in ("stp", "ir-and-stp", "all"):
        results.extend(verify_stp_files(patches, targets, args.stp_dir))

    if args.json:
        print(json.dumps([asdict(r) for r in results], indent=2))
    elif args.markdown:
        print(format_markdown(results))
    else:
        for r in results:
            tag = "PASS" if r.ok else "FAIL"
            print(f"[{tag}] {r.kind:8s} {r.patch:9s} {r.target:3s} {r.metrics}")
            for err in r.errors:
                print(f"       ERROR: {err}", file=sys.stderr)

    failed = sum(1 for r in results if not r.ok)
    if failed:
        print(f"Verification failed: {failed}/{len(results)} check(s) failed.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
