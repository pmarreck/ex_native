observe() {
  local project=$1 target=$2 entry=$3 name=$4
  case $mode in
    oracle)
      local args=(-e "Logger.configure(level: :none); $entry()")
      if [[ $project == logger-app-disabled-default || $project == logger-chain ]]; then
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
