#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

PROJECT_DIR="${SCRIPT_DIR}"
PROJECT_NAME="${GHIDRA_PROJECT_NAME:-scoom-patch}"
FIRMWARE_BIN="${1:-${REPO_ROOT}/firmware/stock/5G0906259L__0002.bin}"
PROCESSOR="${GHIDRA_PROCESSOR:-tricore:LE:32:default}"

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

if [[ ! -f "${FIRMWARE_BIN}" ]]; then
    echo "Error: firmware binary not found: ${FIRMWARE_BIN}" >&2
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

echo "Using analyzeHeadless: ${ANALYZE_HEADLESS}"
echo "Project:               ${PROJECT_DIR}/${PROJECT_NAME}.gpr"
echo "Firmware:              ${FIRMWARE_BIN}"
echo "Processor:             ${PROCESSOR}"

"${ANALYZE_HEADLESS}" "${PROJECT_DIR}" "${PROJECT_NAME}" \
    -import "${FIRMWARE_BIN}" \
    -overwrite \
    -processor "${PROCESSOR}" \
    -loader BinaryLoader \
    -loader-baseAddr 0x80000000 \
    -scriptPath "${SCRIPT_DIR}/scripts" \
    -preScript SetupSimos18MemoryMap.java

echo ""
echo "Done! Open ${PROJECT_DIR}/${PROJECT_NAME}.gpr in Ghidra."
