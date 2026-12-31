# shellcheck shell=sh
# Both SDKs compile once per profile. The runtime selects the worker count.
for profile in debug release; do
    app="./callbacks-$profile"
    development env EXN_ALLOW_MISSING_ELSE=1 "${exn:?}" build "${callback_project:?}" \
        --actor "--$profile" --entry CallbackTrace.main/0 --out "$app"
    for workers in 1 4; do
        result="callback-traces-$profile-$workers"
        clean PATH=/unavailable "EXN_WORKER_THREADS=$workers" "$app" > "$result" 2> callback.err
        test ! -s callback.err || { cat callback.err >&2; exit 1; }
        send_file "$result"
    done
done
