#!/usr/bin/env bash
# Build, pack, verify, stack-test, and checksum all 16 Scoom Patch (.stp v2)
# artifacts (8 patches x s50/a05) without requiring OEM firmware binaries.
#
# Usage:
#   ./tools/build_all_patches.sh [--out-dir=<path>] [--docker|--local]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

OUT_DIR="${REPO_ROOT}/build/release-stp"
DOCKER_FLAG=""

for arg in "$@"; do
    case "$arg" in
        --out-dir=*) OUT_DIR="${arg#*=}" ;;
        --docker)    DOCKER_FLAG="--docker" ;;
        --local)     DOCKER_FLAG="--local" ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

case "${OUT_DIR}" in
    /*) ;;
    *)  OUT_DIR="${REPO_ROOT}/${OUT_DIR}" ;;
esac

ALL_PATCHES=(cbrick cop_off free_sap hsl immo_off multimap sewg swg)
STACKED_PATCHES=(swg sewg multimap cbrick cop_off free_sap hsl)
TARGETS=(s50 a05)

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

mkdir -p "${OUT_DIR}"
rm -f "${OUT_DIR}"/*.stp "${OUT_DIR}/SHA256SUMS.txt"

cd "${REPO_ROOT}"
cargo build --release -p stp
STP_BIN="${REPO_ROOT}/target/release/stp"

for TARGET in "${TARGETS[@]}"; do
    STOCK="${TMP_DIR}/synthetic_${TARGET}.bin"
    python3 "${REPO_ROOT}/tools/make_synthetic_stock.py" --target "${TARGET}" --out "${STOCK}"

    SUFFIX=""
    if [[ "${TARGET}" != "s50" ]]; then
        SUFFIX="_${TARGET}"
    fi

    for NAME in "${ALL_PATCHES[@]}"; do
        STP_FILE="${OUT_DIR}/${NAME}${SUFFIX}.stp"
        BUILD_ARGS=("${NAME}" --stage=elf --target="${TARGET}" --stock="${STOCK}")
        if [[ -n "${DOCKER_FLAG}" ]]; then
            BUILD_ARGS+=("${DOCKER_FLAG}")
        fi
        "${REPO_ROOT}/tools/build_patch.sh" "${BUILD_ARGS[@]}"
        python3 "${REPO_ROOT}/tools/verify_proofs.py" --mode=elf --patch="${NAME}" --target="${TARGET}"
        "${STP_BIN}" pack "src/patches/${NAME}/patch.${TARGET}.json" \
            --stock "${STOCK}" \
            --elf "build/${NAME}/${NAME}.elf" \
            --symbols "build/${NAME}/${NAME}.sym" \
            --out-stp "${STP_FILE}"
        OUT="$("${STP_BIN}" inspect "${STP_FILE}" --stock "${STOCK}")"
        echo "${OUT}"
        grep -q "CRC32: .* (OK)" <<<"${OUT}"
        grep -q "Stock Check: OK" <<<"${OUT}"
    done

    STACKED_FILES=()
    for NAME in "${STACKED_PATCHES[@]}"; do
        STACKED_FILES+=("${OUT_DIR}/${NAME}${SUFFIX}.stp")
    done
    "${STP_BIN}" inject "${STACKED_FILES[@]}" --stock "${STOCK}" -o "${TMP_DIR}/stacked_${TARGET}.bin" --no-xdf
    "${STP_BIN}" check "${STACKED_FILES[@]}" --bin "${TMP_DIR}/stacked_${TARGET}.bin"
    "${STP_BIN}" remove "${STACKED_FILES[@]}" --bin "${TMP_DIR}/stacked_${TARGET}.bin" -o "${TMP_DIR}/stacked_${TARGET}_clean.bin"
    cmp -s "${STOCK}" "${TMP_DIR}/stacked_${TARGET}_clean.bin"

    IMMO_FILE="${OUT_DIR}/immo_off${SUFFIX}.stp"
    "${STP_BIN}" inject "${IMMO_FILE}" --stock "${STOCK}" -o "${TMP_DIR}/immo_${TARGET}.bin" --no-xdf
    "${STP_BIN}" check "${IMMO_FILE}" --bin "${TMP_DIR}/immo_${TARGET}.bin"
    "${STP_BIN}" remove "${IMMO_FILE}" --bin "${TMP_DIR}/immo_${TARGET}.bin" -o "${TMP_DIR}/immo_${TARGET}_clean.bin"
    cmp -s "${STOCK}" "${TMP_DIR}/immo_${TARGET}_clean.bin"
done

python3 "${REPO_ROOT}/tools/verify_proofs.py" --mode=stp --stp-dir="${OUT_DIR}"

(
    cd "${OUT_DIR}"
    LC_ALL=C
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum -- *.stp > SHA256SUMS.txt
    else
        shasum -a 256 -- *.stp > SHA256SUMS.txt
    fi
)

echo "Built and verified 16 .stp patches + SHA256SUMS.txt in ${OUT_DIR}"
