#!/usr/bin/env bash
set -euo pipefail

PDK_ROOT="${1:?usage: fetch.sh <PDK_ROOT>}"

REPO="https://github.com/openecos-projects/icsprout55-pdk.git"
TAG="v2-2026.10.28-r1"
RELEASE="v2-2026.10.28"
CELL_LIB="ICsprout55_SC9T_BASIC_SVT"
ARCHIVE="${CELL_LIB}_liberty_nldm.tar.bz2"
CORNERS=(ss_v1p08_125c tt_v1p2_25c ff_v1p32_-40c)

PDK_DIR="${PDK_ROOT}/icsprout55-pdk"
LIB_DIR="${PDK_DIR}/IP/STD_cell/${CELL_LIB}/liberty"

cleanup() {
  rm -f "${PDK_DIR}/${ARCHIVE}.part" "${PDK_DIR}/${ARCHIVE}"
}
trap cleanup EXIT

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

all_libs_present() {
  local corner
  for corner in "${CORNERS[@]}"; do
    if [ ! -f "${LIB_DIR}/ICsprout55_9TSVT_${corner}_basic_nldm.lib" ]; then
      return 1
    fi
  done
  return 0
}

need_extract=0
if [ ! -d "${PDK_DIR}/.git" ]; then
  echo "[asic-pdk] cloning ${REPO} (${TAG}) -> ${PDK_DIR}"
  mkdir -p "${PDK_ROOT}"
  git clone --depth 1 --branch "${TAG}" "${REPO}" "${PDK_DIR}"
  need_extract=1
else
  current_tag="$(git -C "${PDK_DIR}" describe --tags --exact-match HEAD 2>/dev/null || true)"
  if [ "${current_tag}" != "${TAG}" ]; then
    echo "[asic-pdk] updating ${PDK_DIR} (${current_tag:-unknown} -> ${TAG})"
    git -C "${PDK_DIR}" fetch --depth 1 origin "refs/tags/${TAG}:refs/tags/${TAG}"
    git -C "${PDK_DIR}" checkout --force "${TAG}"
    need_extract=1
  fi
fi

if [ "${need_extract}" -eq 0 ] && all_libs_present; then
  exit 0
fi

cd "${PDK_DIR}"
url="https://github.com/openecos-projects/icsprout55-pdk/releases/download/${RELEASE}/${ARCHIVE}"

echo "[asic-pdk] downloading ${ARCHIVE}"
curl --fail --location --silent --show-error --retry 3 --connect-timeout 30 \
  -o "${ARCHIVE}.part" "${url}"
mv "${ARCHIVE}.part" "${ARCHIVE}"

expected="$(awk -v f="${ARCHIVE}" '$2 == f {print $1}' release-assets.sha256)"
if [ -z "${expected}" ]; then
  echo "error: ${ARCHIVE} not found in release-assets.sha256" >&2
  exit 1
fi

actual="$(sha256_file "${ARCHIVE}")"
if [ "${expected}" != "${actual}" ]; then
  echo "error: sha256 mismatch for ${ARCHIVE}: expected ${expected}, got ${actual}" >&2
  exit 1
fi

echo "[asic-pdk] extracting ${ARCHIVE}"
mkdir -p "IP/STD_cell/${CELL_LIB}"
tar -xjf "${ARCHIVE}" -C "IP/STD_cell/${CELL_LIB}"
