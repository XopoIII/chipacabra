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
MAX_POLLS=6000           # about 12 minutes plus process checks
POST_DOWNLOAD_POLLS=100  # about 10 seconds after the package was captured
INSTALLER_MAX_POLLS=2400 # about 8 minutes plus process checks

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

SUDO_UID="$uid" SUDO_GID="$gid" SUDO_USER="$user" USER="$user" LOGNAME="$user" HOME="$home" \
    "$mas" update "$adam_id" >"$work_dir/mas.out" 2>"$work_dir/mas.err" &
mas_pid=$!

dl_dir="$download_root/$adam_id"
captured=0
captured_at=0
polls=0
mas_status=1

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

    if [ "$captured" -eq 0 ] && [ -s "$dl_dir/receipt" ]; then
        for candidate in "$dl_dir"/*.pkg; do
            [ -f "$candidate" ] || continue
            rm -f "$work_dir/payload.pkg" "$work_dir/receipt"
            if ln "$candidate" "$work_dir/payload.pkg" 2>/dev/null ||
                cp "$candidate" "$work_dir/payload.pkg" 2>/dev/null; then
                if ln "$dl_dir/receipt" "$work_dir/receipt" 2>/dev/null ||
                    cp "$dl_dir/receipt" "$work_dir/receipt" 2>/dev/null; then
                    captured=1
                    captured_at=$polls
                else
                    rm -f "$work_dir/payload.pkg"
                fi
            fi
            break
        done
    fi

    if [ "$captured" -eq 1 ] && [ "$polls" -ge $((captured_at + POST_DOWNLOAD_POLLS)) ]; then
        if mas_has_child; then
            captured_at=$polls
        else
            terminate_pid "$mas_pid"
            wait "$mas_pid" 2>/dev/null
            mas_pid=""
            mas_status=124
            break
        fi
    fi

    if [ "$polls" -ge "$MAX_POLLS" ]; then
        terminate_pid "$mas_pid"
        wait "$mas_pid" 2>/dev/null
        mas_pid=""
        mas_status=125
        break
    fi

    sleep "$POLL_SLEEP"
    polls=$((polls + 1))
done

if [ "$mas_status" -eq 0 ]; then
    exit 0
fi

if [ "$captured" -ne 1 ] || [ ! -f "$work_dir/payload.pkg" ] || [ ! -f "$work_dir/receipt" ]; then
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
