#!/usr/bin/env bash
# Read lock records from the fixture's temporary directory without
# contacting their listening sockets. Mix 1.20 stores two 37-byte slots
# after a selector byte. An unlocked record has port zero and no PID.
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

count=0
for root in "${TMPDIR:?}/"mix_lock_user*; do
    [[ -d $root && ! -L $root ]] || continue
    for lock in "$root"/*; do
        [[ -d $lock && ! -L $lock ]] || continue
        record=$lock/lock_0
        [[ -f $record && ! -L $record ]] || continue
        label=${record#"$TMPDIR/"}
        if summary=$(describe_lock "$record"); then
            printf 'Mix lock %s %s\n' "$label" "$summary"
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
