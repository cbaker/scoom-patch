#!/usr/bin/env python3
"""Generate a synthetic 4 MiB TC1791 flash image for CI and offline testing.

The image contains zero OEM functions: it is filled with 0xA5, carved with
0x00 blank regions aligned to the real-ECU default flash caves expected by
`stp find-cave`, `stp pack`, and `stp inject` for Simos 18.1 (S50 / SC800S50)
and Simos 18.10 (A05 / SCGA050), and stamped with the 4-byte hook verification
signatures (`orig_bytes`) declared in `src/patches/*/patch.<target>.json`.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
IMAGE_SIZE = 0x0040_0000  # 4 MiB flat TC1791 PFLASH dump
FILL_BYTE = 0xA5

PFLASH0_BASE = 0x8000_0000
PFLASH0_UNCACHED = 0xA000_0000
PFLASH0_SIZE = 0x0020_0000
PFLASH1_BASE = 0x8080_0000
PFLASH1_UNCACHED = 0xA080_0000
PFLASH1_SIZE = 0x0020_0000

# File-offset (start, end) blank (0x00) cave regions per target.
# Mapping: PFLASH0 0x80000000..0x801FFFFF -> file 0x000000..0x1FFFFF
#          PFLASH1 0x80800000..0x809FFFFF -> file 0x200000..0x3FFFFF
# ASW1/CAL starts include code_head_guard (0x80) / cal_head_guard (0x100) so
# `stp find-cave` selects the exact real-ECU default cave bases.
SYNTHETIC_CAVES: dict[str, list[tuple[int, int]]] = {
    "s50": [
        (0x036E00, 0x037E00),  # cbrick pinned CBOOT cave (0x80036E00..0x80037E00)
        (0x131080, 0x13FA00),  # ASW1 trailing cave -> 0x80131100
        (0x1FE000, 0x1FFA00),  # ASW2 trailing cave (0x801FE000..0x801FFA00, above multimap hook 0x801FB5C2)
        (0x27CC00, 0x27FA00),  # CAL trailing cave -> 0x8087CD00
        (0x2F0000, 0x2FFA00),  # ASW3 trailing cave (0x808F0000..0x808FFA00)
    ],
    "a05": [
        (0x0D2480, 0x0FFA00),  # ASW1 trailing cave -> 0x800D2500
        (0x1F0000, 0x1FFA00),  # ASW2 trailing cave (0x801F0000..0x801FFA00)
        (0x218D00, 0x219D00),  # cbrick pinned CBOOT cave (0x80818D00..0x80819D00)
        (0x2AFB00, 0x2BFA00),  # CAL trailing cave -> 0x808AFC00
        (0x3E0000, 0x3FFA00),  # ASW3 trailing cave (0x809E0000..0x809FFA00)
    ],
}


def addr_to_file_offset(addr: int) -> int:
    if PFLASH0_BASE <= addr < PFLASH0_BASE + PFLASH0_SIZE:
        return addr - PFLASH0_BASE
    if PFLASH0_UNCACHED <= addr < PFLASH0_UNCACHED + PFLASH0_SIZE:
        return addr - PFLASH0_UNCACHED
    if PFLASH1_BASE <= addr < PFLASH1_BASE + PFLASH1_SIZE:
        return PFLASH0_SIZE + (addr - PFLASH1_BASE)
    if PFLASH1_UNCACHED <= addr < PFLASH1_UNCACHED + PFLASH1_SIZE:
        return PFLASH0_SIZE + (addr - PFLASH1_UNCACHED)
    raise ValueError(f"Address 0x{addr:08X} is outside 4 MiB TC1791 PFLASH range")


def parse_hex_bytes(raw: str) -> bytes:
    cleaned = "".join(raw.split())
    if cleaned.lower().startswith("0x"):
        cleaned = cleaned[2:]
    if not cleaned or len(cleaned) % 2 != 0:
        raise ValueError(f"Invalid hex byte string: {raw!r}")
    return bytes.fromhex(cleaned)


def stamp_manifest_hooks(buf: bytearray, target: str) -> int:
    caves = SYNTHETIC_CAVES[target]
    stamped: dict[int, bytes] = {}
    manifests = sorted((REPO_ROOT / "src" / "patches").glob(f"*/patch.{target}.json"))
    for manifest_path in manifests:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        for hook in manifest.get("hooks", []):
            if not hook.get("enabled", True):
                continue
            orig_hex = hook.get("orig_bytes")
            if orig_hex is None:
                continue
            addr = int(str(hook["address"]), 0)
            orig = parse_hex_bytes(orig_hex)
            if len(orig) != 4:
                raise ValueError(
                    f"{manifest_path}: hook 0x{addr:08X} orig_bytes must be 4 bytes, got {len(orig)}"
                )
            off = addr_to_file_offset(addr)
            end = off + len(orig)
            if end > IMAGE_SIZE:
                raise ValueError(f"{manifest_path}: hook 0x{addr:08X} extends past image end")
            for c_start, c_end in caves:
                if off < c_end and end > c_start:
                    raise ValueError(
                        f"{manifest_path}: hook 0x{addr:08X} (file 0x{off:06X}..0x{end:06X}) "
                        f"overlaps blank cave 0x{c_start:06X}..0x{c_end:06X}"
                    )
            if addr in stamped and stamped[addr] != orig:
                raise ValueError(
                    f"{manifest_path}: conflicting orig_bytes at 0x{addr:08X}"
                )
            buf[off:end] = orig
            stamped[addr] = orig
    return len(stamped)


def build_synthetic_image(target: str) -> bytearray:
    buf = bytearray([FILL_BYTE]) * IMAGE_SIZE
    for start, end in SYNTHETIC_CAVES[target]:
        if not (0 <= start < end <= IMAGE_SIZE):
            raise ValueError(f"Invalid cave range 0x{start:06x}..0x{end:06x} for {target}")
        buf[start:end] = b"\x00" * (end - start)
    stamp_manifest_hooks(buf, target)
    return buf


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Generate a synthetic 4 MiB TC1791 dummy stock firmware image."
    )
    parser.add_argument(
        "--target",
        required=True,
        choices=sorted(SYNTHETIC_CAVES.keys()),
        help="Target ECU generation layout (s50 or a05).",
    )
    parser.add_argument(
        "--out",
        required=True,
        type=Path,
        help="Output path for the synthetic .bin image.",
    )
    args = parser.parse_args()

    image = build_synthetic_image(args.target)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(image)
    print(f"Wrote synthetic {args.target} stock image: {args.out} ({len(image)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
