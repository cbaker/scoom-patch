#!/usr/bin/env bash
# End-to-end build pipeline for #![no_std] Simos 18 Rust patches via Rust-to-C transpilation.
#
# Pipeline:
#   1. Rust (#![no_std]) -> 32-bit LE LLVM Bitcode (.bc)  [local cargo/rustc]
#   2. LLVM Bitcode (.bc) -> Freestanding C (.cbe.c)      [llvm-cbe (local or Docker)]
#   3. Freestanding C -> TriCore TC1791 ELF (.elf)        [tricore-elf-gcc (local or Docker)]
#   4. ELF + patch.json -> Scoom Patch .stp + patched .bin [Rust `stp` CLI]
#
# Usage:
#   ./tools/build_patch.sh <patch_crate> [--stage=bc|c|elf|stp] [--target=<id>] [--ld=<path>] [--stock=<path>] [--docker|--local]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

PATCH_NAME="${1:-example_patch}"
shift || true

STAGE="stp"
USE_DOCKER="${SCOOM_USE_DOCKER:-auto}"
DOCKER_IMAGE="${SCOOM_DOCKER_IMAGE:-scoom-patch-tricore:latest}"
RUST_TARGET="riscv32i-unknown-none-elf"
ECU_TARGET=""
LINKER_SCRIPT=""
STOCK_BIN=""

for arg in "$@"; do
    case "$arg" in
        --stage=*)  STAGE="${arg#*=}" ;;
        --target=*) ECU_TARGET="${arg#*=}" ;;
        --docker)   USE_DOCKER="yes" ;;
        --local)    USE_DOCKER="no" ;;
        --ld=*)     LINKER_SCRIPT="${arg#*=}" ;;
        --stock=*)  STOCK_BIN="${arg#*=}" ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

PATCH_DIR="${REPO_ROOT}/src/patches/${PATCH_NAME}"
OUT_DIR="${REPO_ROOT}/build/${PATCH_NAME}"
mkdir -p "${OUT_DIR}"

if [[ ! -d "${PATCH_DIR}" ]]; then
    echo "Error: patch crate directory not found: ${PATCH_DIR}" >&2
    exit 1
fi

MANIFEST="${PATCH_DIR}/patch.json"
if [[ -n "${ECU_TARGET}" && -f "${PATCH_DIR}/patch.${ECU_TARGET}.json" ]]; then
    MANIFEST="${PATCH_DIR}/patch.${ECU_TARGET}.json"
elif [[ -z "${ECU_TARGET}" && ! -f "${MANIFEST}" && -f "${PATCH_DIR}/patch.s50.json" ]]; then
    MANIFEST="${PATCH_DIR}/patch.s50.json"
fi

if [[ -z "${LINKER_SCRIPT}" ]]; then
    if [[ -n "${ECU_TARGET}" ]]; then
        LINKER_SCRIPT="${REPO_ROOT}/tricore/simos18_${ECU_TARGET}.ld"
    elif [[ -f "${MANIFEST}" ]]; then
        MANIFEST_LD="$(python3 -c 'import json, sys; d=json.load(open(sys.argv[1])); print(d.get("linker_script", ""))' "${MANIFEST}" 2>/dev/null || true)"
        if [[ -n "${MANIFEST_LD}" ]]; then
            LINKER_SCRIPT="${REPO_ROOT}/${MANIFEST_LD}"
        fi
    fi
    LINKER_SCRIPT="${LINKER_SCRIPT:-${REPO_ROOT}/tricore/simos18_s50.ld}"
fi

CARGO_FEATURE_ARGS=()
if [[ -n "${ECU_TARGET}" ]] && grep -q "target-${ECU_TARGET}" "${PATCH_DIR}/Cargo.toml" 2>/dev/null; then
    CARGO_FEATURE_ARGS=(--no-default-features --features "target-${ECU_TARGET}")
fi

run_tricore_tool() {
    if [[ "${USE_DOCKER}" == "yes" ]] || { [[ "${USE_DOCKER}" == "auto" ]] && ! command -v tricore-elf-gcc >/dev/null 2>&1; }; then
        if ! command -v docker >/dev/null 2>&1; then
            echo "Error: neither tricore-elf-gcc nor docker is available." >&2
            exit 1
        fi
        docker run --rm --platform linux/amd64 \
            -v "${REPO_ROOT}:/work" \
            -w /work \
            "${DOCKER_IMAGE}" \
            "$@"
    else
        "$@"
    fi
}

echo "=== [1/4] Rust (#![no_std]) -> LLVM Bitcode (${RUST_TARGET}${ECU_TARGET:+, target-${ECU_TARGET}}) ==="
(
    cd "${REPO_ROOT}"
    cargo rustc \
        -p "${PATCH_NAME}" \
        --lib \
        --target "${RUST_TARGET}" \
        --release \
        ${CARGO_FEATURE_ARGS[@]+"${CARGO_FEATURE_ARGS[@]}"} \
        -- --emit=llvm-bc
)

# Find the newest .bc file emitted for this crate
BC_SRC="$(ls -t "${REPO_ROOT}/target/${RUST_TARGET}/release/deps/${PATCH_NAME}"*.bc 2>/dev/null | head -n 1 || true)"
if [[ -z "${BC_SRC}" || ! -f "${BC_SRC}" ]]; then
    echo "Error: could not locate emitted LLVM bitcode for '${PATCH_NAME}'." >&2
    exit 1
fi

BC_FILE="${OUT_DIR}/${PATCH_NAME}.bc"
cp "${BC_SRC}" "${BC_FILE}"
echo "Emitted bitcode: ${BC_FILE} ($(wc -c < "${BC_FILE}" | tr -d ' ') bytes)"

if [[ "${STAGE}" == "bc" ]]; then
    exit 0
fi

echo "=== [2/4] LLVM Bitcode -> C (llvm-cbe) ==="
CBE_FILE_REL="build/${PATCH_NAME}/${PATCH_NAME}.cbe.c"
LL_FILE_REL="build/${PATCH_NAME}/${PATCH_NAME}.ll"
BC_FILE_REL="build/${PATCH_NAME}/${PATCH_NAME}.bc"
run_tricore_tool llvm-cbe "${BC_FILE_REL}" -o "${CBE_FILE_REL}"
run_tricore_tool sh -c "(command -v llvm-dis-22 || command -v llvm-dis) >/dev/null && \$(command -v llvm-dis-22 || command -v llvm-dis) '${BC_FILE_REL}' -o '${LL_FILE_REL}' || true"

# 1. Strip hosted <stdlib.h>/<alloca.h>/<math.h> includes if llvm-cbe emitted them;
#    tricore/cbe_compat.h supplies freestanding replacements.
# 2. Re-attach ELF section attributes (`#[unsafe(link_section = "...")]`) that llvm-cbe drops.
python3 - "${REPO_ROOT}/${CBE_FILE_REL}" "${REPO_ROOT}/${LL_FILE_REL}" <<'PY'
import pathlib, re, sys
cbe_path = pathlib.Path(sys.argv[1])
ll_path = pathlib.Path(sys.argv[2])
src = cbe_path.read_text(encoding="utf-8", errors="replace")
src = re.sub(r'^\s*#\s*include\s*<(?:stdlib|alloca|math)\.h>\s*$', '/* stripped hosted header for freestanding TC1791 */', src, flags=re.M)

if ll_path.is_file():
    ll_src = ll_path.read_text(encoding="utf-8", errors="replace")
    # Match globals like: @SWG_CAL = ... section ".cal_cave"
    for sym, sec in re.findall(r'^@([A-Za-z_][A-Za-z0-9_$]*)\s*=.*?\bsection\s+"([^"]+)"', ll_src, flags=re.M):
        if sym.startswith("llvm.") or sec.startswith("llvm."):
            continue
        sec_attr = f'__attribute__((section("{sec}")))'
        def_attr = f'__attribute__((section("{sec}"), used))'
        src = re.sub(
            rf'\b({re.escape(sym)})\b(\s*(?:__POSTFIXALIGN__\([^)]*\))?\s*;)',
            rf'{sec_attr} \1\2',
            src,
        )
        src = re.sub(
            rf'\b({re.escape(sym)})\b(\s*(?:__POSTFIXALIGN__\([^)]*\))?\s*=)',
            rf'{def_attr} \1\2',
            src,
        )

cbe_path.write_text(src, encoding="utf-8")
PY
echo "Transpiled C: ${REPO_ROOT}/${CBE_FILE_REL}"

if [[ "${STAGE}" == "c" ]]; then
    exit 0
fi

echo "=== [3/4] C -> Infineon TriCore TC1791 ELF (tricore-elf-gcc) ==="
ELF_FILE_REL="build/${PATCH_NAME}/${PATCH_NAME}.elf"
MAP_FILE_REL="build/${PATCH_NAME}/${PATCH_NAME}.map"
LD_REL="${LINKER_SCRIPT#${REPO_ROOT}/}"

run_tricore_tool tricore-elf-gcc \
    -mcpu=tc1791 \
    -std=gnu11 \
    -Os \
    -ffreestanding \
    -nostdlib \
    -fno-strict-aliasing \
    -ffunction-sections \
    -fdata-sections \
    -Wall \
    -Wno-unused-function \
    -Wno-unused-variable \
    -Wno-builtin-declaration-mismatch \
    -include tricore/cbe_compat.h \
    -T "${LD_REL}" \
    -Wl,--gc-sections,-Map="${MAP_FILE_REL}" \
    "${CBE_FILE_REL}" \
    tricore/tricore_intrinsics.c \
    -o "${ELF_FILE_REL}"

run_tricore_tool tricore-elf-objcopy -O binary -j .text "${ELF_FILE_REL}" "build/${PATCH_NAME}/code_cave.bin"
run_tricore_tool tricore-elf-objcopy -O binary -j .cal_cave "${ELF_FILE_REL}" "build/${PATCH_NAME}/cal_cave.bin"
run_tricore_tool tricore-elf-nm -n "${ELF_FILE_REL}" > "${OUT_DIR}/${PATCH_NAME}.sym"
run_tricore_tool tricore-elf-objdump -d -h "${ELF_FILE_REL}" > "${OUT_DIR}/${PATCH_NAME}.disasm"

echo "Built TriCore ELF: ${REPO_ROOT}/${ELF_FILE_REL}"
echo "  .text     -> ${OUT_DIR}/code_cave.bin ($(wc -c < "${OUT_DIR}/code_cave.bin" | tr -d ' ') bytes)"
echo "  .cal_cave -> ${OUT_DIR}/cal_cave.bin ($(wc -c < "${OUT_DIR}/cal_cave.bin" | tr -d ' ') bytes)"

if [[ "${STAGE}" == "elf" ]]; then
    exit 0
fi

echo "=== [4/4] Pack Scoom Patch (.stp) & Inject Patched .bin ==="
if [[ -f "${MANIFEST}" ]]; then
    STOCK_ARGS=()
    if [[ -n "${STOCK_BIN}" ]]; then
        STOCK_ARGS=(--stock "${STOCK_BIN}")
    fi
    (
        cd "${REPO_ROOT}"
        cargo run --release -p stp -- pack \
            "${MANIFEST}" \
            ${STOCK_ARGS[@]+"${STOCK_ARGS[@]}"} \
            --code-bin "${OUT_DIR}/code_cave.bin" \
            --cal-bin "${OUT_DIR}/cal_cave.bin" \
            --symbols "${OUT_DIR}/${PATCH_NAME}.sym" \
            --out-stp "${REPO_ROOT}/patches/${PATCH_NAME}.stp" \
            --out-bin "${OUT_DIR}/${PATCH_NAME}.bin"
    )
else
    echo "No ${MANIFEST} found; skipping .stp packing."
fi
