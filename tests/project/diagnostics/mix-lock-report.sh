#!/usr/bin/env bash
# Read lock records and local listener state without connecting to sockets.
# Mix 1.20 stores two 37-byte slots after a selector byte. An unlocked
# record has port zero and no PID.
set -uo pipefail

describe_lock() {
    LC_ALL=C od -An -v -w76 -N76 -tu1 -- "$1" | awk '
        NF != 75 || ($1 != 0 && $1 != 1) { exit 1 }
        {
            slot = 2 + 37 * $1
            port = ((($slot * 256 + $(slot+1)) * 256 + $(slot+2)) * 256 + $(slot+3))
            padding = $(slot+4)
            if (port == 0 && padding == 32) {
                print "port=0 recorded_pid=none"
                next
            }
            if (port < 1 || port > 65535 || padding > 31) exit 1
            first = slot + 5 + padding
            for (i = first; i < slot + 37; i++) {
                if ($i < 48 || $i > 57) exit 1
                owner = owner sprintf("%c", $i)
            }
            if (owner !~ /^[1-9][0-9]*$/) exit 1
            printf "port=%d recorded_pid=%s\n", port, owner
        }
        END { if (NR != 1) exit 1 }
    '
}

declare -A listeners=() first_claim=()
read_listeners() {
    local endpoint inode port entries
    if ! entries=$(awk '$2 ~ /^0100007F:[0-9A-F]+$/ && $4 == "0A" && $10 ~ /^[1-9][0-9]*$/ {
        print $2, $10
    }' /proc/net/tcp 2>/dev/null); then
        listener_table_available=false
        return
    fi
    listener_table_available=true
    if [[ -z $entries ]]; then return; fi
    while read -r endpoint inode; do
        port=$((16#${endpoint#*:}))
        listeners[$port]=${listeners[$port]:+${listeners[$port]} }${inode}
    done <<< "$entries"
}

report_listener() {
    local label=$1 port=$2 pid=$3 link fd state=unconfirmed
    local inodes=${listeners[$port]-}
    local -a fds=()
    if [[ -n $inodes ]]; then
        for fd in "/proc/$pid/fd/"*; do
            fds+=("$fd")
            if ((${#fds[@]} >= 64)); then break; fi
        done
        while IFS= read -r -d '' link; do
            if [[ $link =~ ^socket:\[([0-9]+)\]$ && " $inodes " == *" ${BASH_REMATCH[1]} "* ]]; then
                state=observed
                break
            fi
        done < <(readlink -z -- "${fds[@]}" 2>/dev/null)
    elif "$listener_table_available"; then
        inodes=none
    else
        inodes=unavailable
    fi
    printf 'Mix lock listener %s port=%s socket_inodes=%s recorded_pid=%s pid_fd=%s\n' \
        "$label" "$port" "${inodes// /,}" "$pid" "$state"

    if [[ -n ${first_claim[$port]-} ]]; then
        printf 'Mix lock records share port=%s first=%s other=%s\n' "$port" "${first_claim[$port]}" "$label"
    else
        first_claim[$port]=$label
    fi
}

count=0
listeners_read=false
for root in "${TMPDIR:?}/"mix_lock_user*; do
    [[ -d $root && ! -L $root ]] || continue
    for lock in "$root"/*; do
        [[ -d $lock && ! -L $lock ]] || continue
        record=$lock/lock_0
        [[ -f $record && ! -L $record ]] || continue
        label=${record#"$TMPDIR/"}
        if summary=$(describe_lock "$record"); then
            printf 'Mix lock %s %s\n' "$label" "$summary"
            if [[ $summary =~ ^port=([1-9][0-9]*)\ recorded_pid=([1-9][0-9]*)$ ]]; then
                port=${BASH_REMATCH[1]}
                pid=${BASH_REMATCH[2]}
                if ! "$listeners_read"; then
                    read_listeners
                    listeners_read=true
                fi
                report_listener "$label" "$port" "$pid"
            fi
        else
            printf 'Mix lock %s unreadable or unrecognized record\n' "$label"
        fi
        if ((++count == 32)); then
            printf 'Mix lock report reached its 32-record limit\n'
            exit 0
        fi
    done
done
if ((count == 0)); then printf 'Mix lock report found no records\n'; fi
