# shellcheck shell=sh
# The SDK probes provide their own compiler and execution environments.
# Keep these comparisons identical for both ARM64 targets.
for mode in native actor; do
    workers=1
    if test "$mode" = actor; then workers='1 4'; fi
    for profile in debug release; do
        app="./cons-$mode-$profile"
        development "${exn:?}" build cons.ex "--$mode" "--$profile" --entry ConsLoop.main/0 --out "$app"
        for count in $workers; do
            clean "EXN_WORKER_THREADS=$count" "$app" > cons.out 2> cons.err
            diff -u cons.expected cons.out
            test ! -s cons.err || { cat cons.err >&2; exit 1; }
        done
    done
done
