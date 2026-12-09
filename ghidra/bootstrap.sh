#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

PROJECT_DIR="${SCRIPT_DIR}"
PROJECT_NAME="${GHIDRA_PROJECT_NAME:-scoom-patch}"
PROCESSOR="${GHIDRA_PROCESSOR:-tricore:LE:32:default}"
DEFAULT_STOCK="${REPO_ROOT}/firmware/stock/5G0906259L__0002.bin"

INPUT_FILE="${1:-${DEFAULT_STOCK}}"
STOCK_BIN="${2:-${DEFAULT_STOCK}}"

find_analyze_headless() {
    if [[ -n "${GHIDRA_INSTALL_DIR:-}" && -x "${GHIDRA_INSTALL_DIR}/support/analyzeHeadless" ]]; then
        echo "${GHIDRA_INSTALL_DIR}/support/analyzeHeadless"
        return 0
    fi
    if command -v analyzeHeadless >/dev/null 2>&1; then
        command -v analyzeHeadless
        return 0
    fi
    if command -v mdfind >/dev/null 2>&1; then
        local found
        found="$(mdfind -name "analyzeHeadless" 2>/dev/null | grep -E '/support/analyzeHeadless$' | head -n 1 || true)"
        if [[ -n "${found}" && -x "${found}" ]]; then
            echo "${found}"
            return 0
        fi
    fi
    for candidate in \
        /Applications/ghidra*/support/analyzeHeadless \
        /opt/homebrew/Caskroom/ghidra/*/*/support/analyzeHeadless \
        "${HOME}"/Documents/ghidra*/support/analyzeHeadless \
        "${HOME}"/ghidra*/support/analyzeHeadless; do
        if [[ -x "${candidate}" ]]; then
            echo "${candidate}"
            return 0
        fi
    done
    return 1
}

ANALYZE_HEADLESS="$(find_analyze_headless || true)"
if [[ -z "${ANALYZE_HEADLESS}" ]]; then
    echo "Error: could not find Ghidra's analyzeHeadless." >&2
    echo "Set GHIDRA_INSTALL_DIR=/path/to/ghidra_X.Y.Z_PUBLIC and retry." >&2
    exit 1
fi

if [[ ! -f "${INPUT_FILE}" ]]; then
    echo "Error: input file not found: ${INPUT_FILE}" >&2
    exit 1
fi

if [[ -z "${JAVA_HOME:-}" ]]; then
    for jdk_candidate in \
        /opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home \
        /opt/homebrew/opt/openjdk/libexec/openjdk.jdk/Contents/Home \
        /usr/local/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home \
        /usr/local/opt/openjdk/libexec/openjdk.jdk/Contents/Home; do
        if [[ -x "${jdk_candidate}/bin/java" ]]; then
            export JAVA_HOME="${jdk_candidate}"
            export PATH="${JAVA_HOME}/bin:${PATH}"
            break
        fi
    done
fi

TARGET_PROJECT="${PROJECT_NAME}"
POST_ARGS=(-postScript ApplySimos18S50Symbols.java)

if [[ "${INPUT_FILE}" == *.stp ]]; then
    PATCH_STP="$(cd "$(dirname "${INPUT_FILE}")" && pwd)/$(basename "${INPUT_FILE}")"
    PATCH_STEM="$(basename "${PATCH_STP}" .stp)"
    FIRMWARE_BIN="${REPO_ROOT}/build/${PATCH_STEM}/${PATCH_STEM}.bin"
    SYM_FILE="${REPO_ROOT}/build/${PATCH_STEM}/${PATCH_STEM}.sym"
    TARGET_PROJECT="${PROJECT_NAME}/patched"
    if [[ -f "${SYM_FILE}" ]]; then
        POST_ARGS+=(-postScript AnnotateStpPatch.java "${PATCH_STP}" "${SYM_FILE}")
    else
        POST_ARGS+=(-postScript AnnotateStpPatch.java "${PATCH_STP}")
    fi

    (
        cd "${REPO_ROOT}"
        cargo run --release -p stp -- inject "${PATCH_STP}" --stock "${STOCK_BIN}" -o "${FIRMWARE_BIN}"
    )
else
    FIRMWARE_BIN="${INPUT_FILE}"
fi

echo "Using analyzeHeadless: ${ANALYZE_HEADLESS}"
echo "Project:               ${PROJECT_DIR}/${TARGET_PROJECT}"
echo "Firmware:              ${FIRMWARE_BIN}"
echo "Processor:             ${PROCESSOR}"

"${ANALYZE_HEADLESS}" "${PROJECT_DIR}" "${TARGET_PROJECT}" \
    -import "${FIRMWARE_BIN}" \
    -overwrite \
    -processor "${PROCESSOR}" \
    -loader BinaryLoader \
    -loader-baseAddr 0x80000000 \
    -scriptPath "${SCRIPT_DIR}/scripts" \
    -preScript SetupSimos18MemoryMap.java \
    ${POST_ARGS[@]+"${POST_ARGS[@]}"}

echo ""
if [[ "${INPUT_FILE}" == *.stp ]]; then
    echo "Done! Open ${PROJECT_DIR}/${PROJECT_NAME}.gpr -> /patched/${PATCH_STEM}.bin in Ghidra."
    echo "Check Window -> Bookmarks (categories 'Simos18: S50' and 'STP: ...') to jump to symbols and hunks."
else
    echo "Done! Open ${PROJECT_DIR}/${PROJECT_NAME}.gpr in Ghidra."
fi
