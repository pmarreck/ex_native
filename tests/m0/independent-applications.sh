#!/usr/bin/env bash
# Run in two separate derivations. Only the comparison sees both outputs.
set -euo pipefail
sources=$1
mode=$2
export MIX_ENV=dev HOME=$PWD
mkdir "$out"
cp -r --no-preserve=mode,ownership "$sources/project/application-startup" startup
cp -r --no-preserve=mode,ownership "$sources/project/appenv" lifecycle
cp "$sources/project/environment-lifecycle/env_lifecycle.ex" lifecycle/lib/
cp "$sources/project/environment-lifecycle/runtime.exs" lifecycle/config/
cp "$sources/project/environment-lifecycle/mix.exs" lifecycle/

for project in application-concurrent logger-app-disabled-default logger-application-resource; do
  cp -r --no-preserve=mode,ownership "$sources/project/$project" "$project"
done
if [[ $mode == oracle ]]; then
  for project in startup lifecycle application-concurrent logger-app-disabled-default logger-application-resource; do
    (cd "$project" && mix compile)
  done
fi

observe() {
  local project=$1 target=$2 entry=$3 name=$4
  case $mode in
    oracle)
      local args=(-e "Logger.configure(level: :none); $entry()")
      if [[ $project == logger-app-disabled-default ]]; then
        args=(probe.exs)
      fi
      (cd "$project" && mix run --no-start --no-compile "${args[@]}") >"$out/$name"
      ;;
    rust)
      # Upstream-style projects contain ordinary Elixir case statements.
      EXN_ALLOW_MISSING_ELSE=1 exn emit-rust "$project" "--$target" \
        --entry "$entry/0" --out-dir "$name"
      cargo build --manifest-path "$name/Cargo.toml" --offline --frozen
      env -i PATH=/unavailable "$name/target/debug/exnative-application" >"$out/$name"
      ;;
    *) exit 2 ;;
  esac
  test -s "$out/$name"
}

observe startup actor NativeAppStartup.lifecycle boot
observe startup native NativeAppStartup.metadata metadata
observe lifecycle native EnvLifecycle.main native-env
observe lifecycle actor EnvLifecycle.actor_main actor-env
grep -Fx 'lifecycle complete' "$out/boot"
grep -Fx 'actor complete' "$out/actor-env"

# All three paths through this handler must retain the failing source
# function, arity, file and line, including when the payload is a tuple.
fixture=$sources/project/actor-caught-stacktrace/fixture.ex
if [[ $mode == oracle ]]; then
  elixir -r "$fixture" -e 'NativeCaughtStacktrace.main()' >"$out/frames"
else
  exn emit-rust "$fixture" --actor --out-dir frames
  cargo build --manifest-path frames/Cargo.toml --offline --frozen
  env -i PATH=/unavailable frames/target/debug/exnative-application >"$out/frames"
fi
grep -Fx completed "$out/frames"

observe application-concurrent actor NativeConcurrentStartupProbe.main concurrent
observe logger-application-resource actor NativeLoggerResource.main resource
observe logger-app-disabled-default actor NativeLoggerBoot.main logger
grep -Fx completed "$out/concurrent"
grep -Fx completed "$out/resource"
grep -Fx completed "$out/logger"
