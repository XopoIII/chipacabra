#!/bin/sh
# Install a prebuilt chipacabra CLI (`cpc`) release on macOS.
#
# Usage:
#   curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh
#
# Environment overrides:
#   CHIPACABRA_VERSION      Release tag with or without the leading "v" (default: latest)
#   CHIPACABRA_INSTALL_DIR  Destination directory (default: $HOME/.local/bin)
#   CHIPACABRA_BASE_URL     Releases base URL (used for testing)
set -eu

repo="Xopoiii/chipacabra"
base_url="${CHIPACABRA_BASE_URL:-https://github.com/${repo}/releases}"
if [ -n "${CHIPACABRA_VERSION:-}" ]; then
    tag="v${CHIPACABRA_VERSION#v}"
    download_url="${base_url}/download/${tag}"
else
    download_url="${base_url}/latest/download"
fi
install_dir="${CHIPACABRA_INSTALL_DIR:-${HOME}/.local/bin}"

fail() {
    printf 'install.sh: %s\n' "$1" >&2
    exit 1
}

case "$(uname -s)" in
    Darwin) ;;
    *) fail "unsupported operating system: $(uname -s) (this script supports macOS; use install.ps1 on Windows)" ;;
esac

case "$(uname -m)" in
    arm64 | aarch64) target="aarch64-apple-darwin" ;;
    x86_64 | amd64) target="x86_64-apple-darwin" ;;
    *) fail "unsupported architecture: $(uname -m)" ;;
esac

archive="cpc-${target}.tar.gz"
tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/chipacabra.XXXXXX")
cleanup() {
    rm -rf "$tmp_dir"
}
trap cleanup EXIT HUP INT TERM

if command -v curl >/dev/null 2>&1; then
    fetch() { curl -fsSL "$1" -o "$2"; }
elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -qO "$2" "$1"; }
else
    fail "curl or wget is required"
fi

printf 'Downloading %s...\n' "$archive"
fetch "${download_url}/${archive}" "${tmp_dir}/${archive}"
fetch "${download_url}/SHA256SUMS" "${tmp_dir}/SHA256SUMS"

expected=$(awk -v file="$archive" '{ name = $2; sub(/^\*/, "", name) } name == file { print $1; exit }' "${tmp_dir}/SHA256SUMS")
[ -n "$expected" ] || fail "no checksum for ${archive} in SHA256SUMS"

if command -v shasum >/dev/null 2>&1; then
    actual=$(shasum -a 256 "${tmp_dir}/${archive}" | awk '{ print $1 }')
elif command -v sha256sum >/dev/null 2>&1; then
    actual=$(sha256sum "${tmp_dir}/${archive}" | awk '{ print $1 }')
else
    fail "shasum or sha256sum is required to verify the download"
fi
[ "$actual" = "$expected" ] || fail "SHA-256 checksum mismatch for ${archive}"

tar -xzf "${tmp_dir}/${archive}" -C "${tmp_dir}"
[ -f "${tmp_dir}/cpc" ] || fail "archive does not contain cpc"
mkdir -p "$install_dir"
install -m 755 "${tmp_dir}/cpc" "${install_dir}/cpc"

version=$("${install_dir}/cpc" --version)
printf 'Installed %s to %s\n' "$version" "${install_dir}/cpc"
case ":${PATH:-}:" in
    *":${install_dir}:"*) ;;
    *)
        printf '\n%s is not on your PATH. Add it to your shell profile:\n' "$install_dir"
        # shellcheck disable=SC2016 # $PATH is meant literally in the printed instruction
        printf '  export PATH="%s:$PATH"\n' "$install_dir"
        ;;
esac
printf '\nNext steps: cpc check, cpc tui, cpc upgrade --all\n'
