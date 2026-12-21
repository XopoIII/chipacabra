#!/bin/sh
# Installs one Mac App Store update downloaded by `mas`.
#
# Runs as root from `osascript ... with administrator privileges`. mas 7.0.0
# can hang after storedownloadd rejects its PKInstallClient step with
# PKInstallErrorDomain 201 on recent macOS releases. This wrapper keeps hard
# links to the downloaded pkg and receipt while mas runs, kills a hung mas,
# installs the package with /usr/sbin/installer, and restores the MAS receipt.
set -u

if [ "$#" -lt 8 ]; then
    echo "usage: $0 adam_id bundle_path download_root mas uid gid user home" >&2
    exit 2
fi

adam_id="$1"
bundle_path="$2"
download_root="$3"
mas="$4"
uid="$5"
gid="$6"
user="$7"
home="$8"

POLL_SLEEP=0.1
FAST_POLL_SLEEP=0.002
MAX_SECONDS=900          # overall safety timeout for one App Store update
VALIDATE_POLLS=5         # about 0.5 seconds of stable package before parsing it
SETTLE_POLLS=20          # about 2 seconds after the package is ready
INSTALLER_MAX_POLLS=2400 # about 8 minutes plus process checks

# Capture helpers. Kept free of side effects outside their arguments so the
# Rust tests can source this block up to the end-capture marker.
file_signature() {
    /usr/bin/stat -f '%i:%z:%Fm' "$1" 2>/dev/null
}

# Prints the newest non-empty regular .pkg in a directory, or nothing.
latest_pkg() {
    find_dir="$1"
    for candidate in "$find_dir"/*.pkg; do
        [ -f "$candidate" ] || continue
        [ -s "$candidate" ] || continue
        key=$(/usr/bin/stat -f '%Fm %i' "$candidate" 2>/dev/null) || continue
        printf '%s\t%s\n' "$key" "$candidate"
    done | /usr/bin/sort -k1,1nr -k2,2nr | /usr/bin/head -n 1 | /usr/bin/cut -f2-
}

# Atomically points target at source, preferring a hard link.
link_file() {
    source_file="$1"
    target_file="$2"
    temp_link="$target_file.tmp.$$"
    rm -f "$temp_link"
    if /bin/ln "$source_file" "$temp_link" 2>/dev/null ||
        /bin/cp "$source_file" "$temp_link" 2>/dev/null; then
        /bin/mv -f "$temp_link" "$target_file"
    else
        rm -f "$temp_link"
        return 1
    fi
}

# Whether a downloaded package looks complete enough to hand to installer.
package_valid() {
    [ -s "$1" ] || return 1
    if [ -x /usr/bin/xar ]; then
        /usr/bin/xar -tf "$1" >/dev/null 2>&1
    else
        /usr/sbin/pkgutil --check-signature "$1" >/dev/null 2>&1
    fi
}
# --- end capture helpers ---

mas_pid=""
installer_pid=""
work_dir=""

process_running() {
    state=$(ps -o stat= -p "$1" 2>/dev/null | tr -d '[:space:]')
    [ -n "$state" ] || return 1
    case "$state" in
        Z*) return 1 ;;
        *) return 0 ;;
    esac
}

terminate_pid() {
    term_pid="$1"
    process_running "$term_pid" || return 0
    kill "$term_pid" 2>/dev/null || true
    term_tries=0
    while process_running "$term_pid" && [ "$term_tries" -lt 20 ]; do
        sleep 0.1
        term_tries=$((term_tries + 1))
    done
    if process_running "$term_pid"; then
        kill -9 "$term_pid" 2>/dev/null || true
        term_tries=0
        while process_running "$term_pid" && [ "$term_tries" -lt 20 ]; do
            sleep 0.1
            term_tries=$((term_tries + 1))
        done
    fi
}

mas_has_child() {
    ps -ax -o pid=,ppid= 2>/dev/null |
        awk -v parent="$mas_pid" '$2 == parent { found = 1 } END { exit(found ? 0 : 1) }'
}

kill_stale_mas() {
    ps -ax -o pid=,args= 2>/dev/null | awk -v id="$adam_id" '
        {
            line = $0
            sub(/^[[:space:]]*[0-9]+[[:space:]]+/, "", line)
            if (line ~ ("(^|/)mas update " id "$")) print $1
        }
    ' | while read -r stale_pid; do
        terminate_pid "$stale_pid"
    done
}

# shellcheck disable=SC2329  # invoked from the EXIT trap below
cleanup() {
    if [ -n "$mas_pid" ] && process_running "$mas_pid"; then
        terminate_pid "$mas_pid"
    fi
    if [ -n "$installer_pid" ] && process_running "$installer_pid"; then
        terminate_pid "$installer_pid"
    fi
    if [ -n "$work_dir" ]; then
        rm -rf "$work_dir"
    fi
}

trap cleanup 0
trap 'exit 1' HUP INT TERM

work_dir=$(/usr/bin/mktemp -d "${TMPDIR:-/tmp}/chipacabra-appstore.XXXXXX") || {
    echo "cannot create a temporary directory" >&2
    exit 1
}

kill_stale_mas

original_receipt="$work_dir/original-receipt"
if [ -f "$bundle_path/Contents/_MASReceipt/receipt" ]; then
    /bin/cp "$bundle_path/Contents/_MASReceipt/receipt" "$original_receipt" 2>/dev/null ||
        rm -f "$original_receipt"
fi

SUDO_UID="$uid" SUDO_GID="$gid" SUDO_USER="$user" USER="$user" LOGNAME="$user" HOME="$home" \
    "$mas" update "$adam_id" >"$work_dir/mas.out" 2>"$work_dir/mas.err" &
mas_pid=$!

dl_dir="$download_root/$adam_id"
captured=0
pkg_sig=""
receipt_sig=""
pkg_changed=0
pkg_valid=0
stable_polls=0
settle_polls=0
ready=0
polls=0
started_at=$(/bin/date +%s)
mas_status=1

# Keeps payload.pkg and receipt pointed at the newest files in the App Store
# download folder. The package is linked as soon as it starts downloading, not
# only when receipt appears: storedownloadd can delete the folder moments after
# writing receipt.
refresh_capture() {
    pkg_changed=0
    [ -d "$dl_dir" ] || return 1
    candidate=$(latest_pkg "$dl_dir")
    if [ -n "$candidate" ]; then
        next_pkg_sig=$(file_signature "$candidate")
        if [ -n "$next_pkg_sig" ] && [ "$next_pkg_sig" != "$pkg_sig" ]; then
            if link_file "$candidate" "$work_dir/payload.pkg"; then
                pkg_sig="$next_pkg_sig"
                captured=1
                pkg_changed=1
            fi
        fi
    fi
    if [ -s "$dl_dir/receipt" ]; then
        next_receipt_sig=$(file_signature "$dl_dir/receipt")
        if [ -n "$next_receipt_sig" ] && [ "$next_receipt_sig" != "$receipt_sig" ]; then
            if link_file "$dl_dir/receipt" "$work_dir/receipt"; then
                receipt_sig="$next_receipt_sig"
            fi
        fi
    fi
    return 0
}

while :; do
    if ! process_running "$mas_pid"; then
        if wait "$mas_pid"; then
            mas_status=0
        else
            mas_status=$?
        fi
        mas_pid=""
        break
    fi

    refresh_capture || true
    if [ "$captured" -eq 1 ]; then
        if [ "$pkg_changed" -eq 1 ]; then
            pkg_valid=0
            stable_polls=0
            ready=0
            settle_polls=0
        else
            stable_polls=$((stable_polls + 1))
        fi
    fi

    if [ "$captured" -eq 1 ] && [ "$pkg_valid" -eq 0 ] &&
        [ "$stable_polls" -ge "$VALIDATE_POLLS" ]; then
        if package_valid "$work_dir/payload.pkg"; then
            pkg_valid=1
        else
            stable_polls=0
        fi
    fi

    if [ "$pkg_valid" -eq 1 ] && [ "$ready" -eq 0 ]; then
        if [ -f "$work_dir/receipt" ] || [ ! -d "$dl_dir" ]; then
            ready=1
            settle_polls=0
        fi
    fi

    if [ "$ready" -eq 1 ]; then
        settle_polls=$((settle_polls + 1))
        if [ "$settle_polls" -ge "$SETTLE_POLLS" ]; then
            if mas_has_child; then
                settle_polls=0
            else
                terminate_pid "$mas_pid"
                wait "$mas_pid" 2>/dev/null
                mas_pid=""
                mas_status=124
                break
            fi
        fi
    fi

    if [ $((polls % 100)) -eq 0 ]; then
        now=$(/bin/date +%s)
        if [ $((now - started_at)) -ge "$MAX_SECONDS" ]; then
            terminate_pid "$mas_pid"
            wait "$mas_pid" 2>/dev/null
            mas_pid=""
            mas_status=125
            break
        fi
    fi

    sleep_time="$POLL_SLEEP"
    if [ "$pkg_valid" -eq 1 ] && [ "$ready" -eq 0 ] &&
        [ ! -f "$work_dir/receipt" ] && [ -d "$dl_dir" ]; then
        sleep_time="$FAST_POLL_SLEEP"
    fi
    sleep "$sleep_time"
    polls=$((polls + 1))
done

if [ "$mas_status" -eq 0 ]; then
    exit 0
fi

refresh_capture || true
if [ "$captured" -eq 1 ] && [ "$pkg_valid" -eq 0 ] &&
    package_valid "$work_dir/payload.pkg"; then
    pkg_valid=1
fi
if [ ! -f "$work_dir/receipt" ] && [ -f "$original_receipt" ]; then
    /bin/cp "$original_receipt" "$work_dir/receipt" 2>/dev/null || true
fi

if [ "$captured" -ne 1 ] || [ ! -f "$work_dir/payload.pkg" ] ||
    [ ! -f "$work_dir/receipt" ]; then
    {
        case "$mas_status" in
            124) echo "App Store update hung after downloading and no package was captured" ;;
            125) echo "App Store update timed out before the download completed" ;;
            *) echo "App Store update failed (mas exit status $mas_status)" ;;
        esac
        if [ -s "$work_dir/mas.err" ]; then
            echo "--- mas stderr ---"
            tail -n 20 "$work_dir/mas.err"
        fi
        if [ -s "$work_dir/mas.out" ]; then
            echo "--- mas stdout ---"
            tail -n 20 "$work_dir/mas.out"
        fi
    } >&2
    exit 1
fi

if [ "$pkg_valid" -ne 1 ]; then
    {
        echo "captured App Store package is incomplete or corrupt"
        if [ -s "$work_dir/mas.err" ]; then
            echo "--- mas stderr ---"
            tail -n 20 "$work_dir/mas.err"
        fi
        if [ -s "$work_dir/mas.out" ]; then
            echo "--- mas stdout ---"
            tail -n 20 "$work_dir/mas.out"
        fi
    } >&2
    exit 1
fi

/usr/sbin/installer -dumplog -pkg "$work_dir/payload.pkg" -target / \
    >"$work_dir/installer.out" 2>"$work_dir/installer.err" &
installer_pid=$!
installer_polls=0
while process_running "$installer_pid"; do
    if [ "$installer_polls" -ge "$INSTALLER_MAX_POLLS" ]; then
        terminate_pid "$installer_pid"
        wait "$installer_pid" 2>/dev/null
        installer_pid=""
        installer_status=124
        break
    fi
    sleep 0.2
    installer_polls=$((installer_polls + 1))
done
if [ -n "$installer_pid" ]; then
    if wait "$installer_pid"; then
        installer_status=0
    else
        installer_status=$?
    fi
    installer_pid=""
fi

if [ "$installer_status" -ne 0 ]; then
    {
        echo "App Store package installer failed (exit status $installer_status)"
        if [ "$installer_status" -eq 124 ]; then
            echo "installer timed out"
        fi
        if [ -s "$work_dir/installer.err" ]; then
            echo "--- installer stderr ---"
            tail -n 20 "$work_dir/installer.err"
        fi
        if [ -s "$work_dir/installer.out" ]; then
            echo "--- installer stdout ---"
            tail -n 20 "$work_dir/installer.out"
        fi
        if [ -s "$work_dir/mas.err" ]; then
            echo "--- mas stderr ---"
            tail -n 20 "$work_dir/mas.err"
        fi
    } >&2
    exit 1
fi

if [ ! -d "$bundle_path" ]; then
    parsed=$(sed -n 's/.*PackageKit: Registered bundle \(.*\) for uid 0.*/\1/p' \
        "$work_dir/installer.err" "$work_dir/installer.out" 2>/dev/null | head -n 1)
    if [ -n "$parsed" ] && [ -d "$parsed" ]; then
        bundle_path="$parsed"
    fi
fi

if [ ! -d "$bundle_path" ]; then
    echo "installed application bundle not found at $bundle_path" >&2
    exit 1
fi

receipt_dir="$bundle_path/Contents/_MASReceipt"
receipt_target="$receipt_dir/receipt"
if [ ! -d "$receipt_dir" ]; then
    if ! mkdir -p "$receipt_dir" || ! chown 0:0 "$receipt_dir" || ! chmod 755 "$receipt_dir"; then
        echo "cannot prepare MAS receipt directory $receipt_dir" >&2
        exit 1
    fi
fi
if ! rm -f "$receipt_target" || ! cp "$work_dir/receipt" "$receipt_target" ||
    ! chown 0:0 "$receipt_target" || ! chmod 755 "$receipt_target"; then
    echo "cannot install MAS receipt at $receipt_target" >&2
    exit 1
fi

/usr/bin/mdimport "$bundle_path" >/dev/null 2>&1 ||
    echo "warning: mdimport failed for $bundle_path" >&2

lsregister="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [ -x "$lsregister" ]; then
    "$lsregister" -f "$bundle_path" >/dev/null 2>&1 || true
fi

exit 0
