#!/bin/sh
# Install the chipacabra desktop app and the `cpc` CLI on macOS or Linux.
#
# Usage:
#   curl -fsSL https://github.com/Xopoiii/chipacabra/releases/latest/download/install.sh | sh
#
# Environment overrides:
#   CHIPACABRA_VERSION      Release tag with or without the leading "v" (default: latest)
#   CHIPACABRA_INSTALL_DIR  CLI destination directory (default: $HOME/.local/bin)
#   CHIPACABRA_APP_DIR      App destination directory (default: /Applications when writable,
#                           otherwise $HOME/Applications)
#   CHIPACABRA_BASE_URL     Releases base URL (used for testing)
#   CHIPACABRA_LAUNCH       What to start: gui, tui or none (skips the prompt)
#   CHIPACABRA_NO_LAUNCH    Set to 1 to skip the prompt and start nothing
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
if [ -n "${CHIPACABRA_APP_DIR:-}" ]; then
    app_dir="${CHIPACABRA_APP_DIR}"
elif [ -d /Applications ] && [ -w /Applications ]; then
    app_dir="/Applications"
else
    app_dir="${HOME}/Applications"
fi
launch="${CHIPACABRA_LAUNCH:-}"
if [ "${CHIPACABRA_NO_LAUNCH:-}" = "1" ]; then
    launch="none"
fi
case "$launch" in
    "" | gui | tui | none) ;;
    *) printf 'install.sh: invalid CHIPACABRA_LAUNCH value: %s (use gui, tui or none)\n' "$launch" >&2; exit 1 ;;
esac

fail() {
    printf 'install.sh: %s\n' "$1" >&2
    exit 1
}

case "$(uname -s)" in
    Darwin)
        os="macos"
        case "$(uname -m)" in
            arm64 | aarch64) target="aarch64-apple-darwin" ;;
            x86_64 | amd64) target="x86_64-apple-darwin" ;;
            *) fail "unsupported architecture: $(uname -m)" ;;
        esac
        ;;
    Linux)
        os="linux"
        case "$(uname -m)" in
            aarch64 | arm64) target="aarch64-unknown-linux-gnu" ;;
            x86_64 | amd64) target="x86_64-unknown-linux-gnu" ;;
            *) fail "unsupported architecture: $(uname -m)" ;;
        esac
        ;;
    *) fail "unsupported operating system: $(uname -s) (this script supports macOS and Linux; use install.ps1 on Windows)" ;;
esac

cli_archive="cpc-${target}.tar.gz"
gui_archive="chipacabra-gui-${target}.tar.gz"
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

checksum_for() {
    awk -v file="$1" '{ name = $2; sub(/^\*/, "", name) } name == file { print $1; exit }' "${tmp_dir}/SHA256SUMS"
}

sha256_of() {
    if command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{ print $1 }'
    elif command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{ print $1 }'
    else
        fail "shasum or sha256sum is required to verify the download"
    fi
}

verify_archive() {
    archive="$1"
    expected=$(checksum_for "$archive")
    [ -n "$expected" ] || fail "no checksum for ${archive} in SHA256SUMS"
    actual=$(sha256_of "${tmp_dir}/${archive}")
    [ "$actual" = "$expected" ] || fail "SHA-256 checksum mismatch for ${archive}"
}

printf 'Downloading %s, %s and SHA256SUMS...\n' "$gui_archive" "$cli_archive"
fetch "${download_url}/${gui_archive}" "${tmp_dir}/${gui_archive}"
fetch "${download_url}/${cli_archive}" "${tmp_dir}/${cli_archive}"
fetch "${download_url}/SHA256SUMS" "${tmp_dir}/SHA256SUMS"

verify_archive "$gui_archive"
verify_archive "$cli_archive"

mkdir -p "${tmp_dir}/gui"
tar -xzf "${tmp_dir}/${gui_archive}" -C "${tmp_dir}/gui"
tar -xzf "${tmp_dir}/${cli_archive}" -C "${tmp_dir}"
[ -f "${tmp_dir}/cpc" ] || fail "${cli_archive} does not contain cpc"
if [ "$os" = "macos" ]; then
    [ -d "${tmp_dir}/gui/chipacabra.app" ] || fail "${gui_archive} does not contain chipacabra.app"
    [ -x "${tmp_dir}/gui/chipacabra.app/Contents/MacOS/chipacabra-gui" ] \
        || fail "${gui_archive} does not contain a runnable chipacabra.app"
else
    [ -x "${tmp_dir}/gui/chipacabra-gui" ] \
        || fail "${gui_archive} does not contain a runnable chipacabra-gui"
fi

mkdir -p "$install_dir"
install -m 755 "${tmp_dir}/cpc" "${install_dir}/cpc"

cpc_version=$("${install_dir}/cpc" --version)
printf 'Installed %s to %s\n' "$cpc_version" "${install_dir}/cpc"

if [ "$os" = "macos" ]; then
    mkdir -p "$app_dir"
    app_dest="${app_dir}/chipacabra.app"
    rm -rf "$app_dest"
    cp -R "${tmp_dir}/gui/chipacabra.app" "${app_dest}"
    app_version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' \
        "${app_dest}/Contents/Info.plist")
    printf 'Installed chipacabra %s to %s\n' "$app_version" "${app_dest}"
else
    data_home="${XDG_DATA_HOME:-${HOME}/.local/share}"
    install -m 755 "${tmp_dir}/gui/chipacabra-gui" "${install_dir}/chipacabra-gui"
    mkdir -p "${data_home}/applications" "${data_home}/icons/hicolor/128x128/apps"
    icon_dest="${data_home}/icons/hicolor/128x128/apps/chipacabra.png"
    if [ -f "${tmp_dir}/gui/chipacabra.png" ]; then
        install -m 644 "${tmp_dir}/gui/chipacabra.png" "${icon_dest}"
    fi
    sed -e "s|__BIN__|${install_dir}/chipacabra-gui|g" \
        -e "s|__ICON__|${icon_dest}|g" \
        "${tmp_dir}/gui/chipacabra.desktop" \
        > "${data_home}/applications/chipacabra.desktop"
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "${data_home}/applications" >/dev/null 2>&1 || :
    fi
    app_dest="${install_dir}/chipacabra-gui"
    printf 'Installed chipacabra to %s\n' "${app_dest}"
fi

case ":${PATH:-}:" in
    *":${install_dir}:"*) ;;
    *)
        printf '\n%s is not on your PATH. Add it to your shell profile:\n' "$install_dir"
        # shellcheck disable=SC2016 # $PATH is meant literally in the printed instruction
        printf '  export PATH="%s:$PATH"\n' "$install_dir"
        ;;
esac

if [ -z "$launch" ]; then
    if ( : </dev/tty ) 2>/dev/null; then
        printf '\nWhat do you want to launch?\n'
        printf '  1) chipacabra desktop app\n'
        printf '  2) cpc terminal UI (TUI)\n'
        printf '  3) Nothing\n'
        printf 'Choice [1]: '
        if IFS= read -r choice </dev/tty; then
            :
        else
            choice=""
        fi
        case "${choice:-1}" in
            1 | g | G | gui | GUI) launch="gui" ;;
            2 | t | T | tui | TUI) launch="tui" ;;
            3 | n | N | none | NONE) launch="none" ;;
            *) fail "invalid launch choice: ${choice}" ;;
        esac
    else
        launch="none"
    fi
fi

case "$launch" in
    gui)
        printf '\nLaunching %s...\n' "$app_dest"
        if [ "$os" = "macos" ]; then
            open "$app_dest"
        else
            nohup "$app_dest" >/dev/null 2>&1 &
        fi
        ;;
    tui)
        if ( : </dev/tty ) 2>/dev/null; then
            cleanup
            trap - EXIT HUP INT TERM
            exec "${install_dir}/cpc" tui </dev/tty >/dev/tty 2>&1
        fi
        fail "the terminal UI needs an interactive terminal"
        ;;
    none)
        printf '\nNext steps: open %s, or run %s tui for the terminal UI.\n' \
            "$app_dest" "${install_dir}/cpc"
        ;;
esac
