#!/usr/bin/env bash
# Assemble the unexpanded Elixir calls for both the survey and native
# application. The pinned generator independently checks the entire file.
set -euo pipefail
export LC_ALL=C
inputs=$1
manifest=$2
mkdir -p "$out/lib" "$out/src"
cp "$3" "$out/lib/case_funs.ex"
cp "$4" "$out/src/translation_basics.erl"
cp "$5" "$out/src/translation_effects.erl"
cat >"$out/mix.exs" <<'EX'
defmodule NativeOracle.MixProject do
  use Mix.Project

  def project, do: [app: :native_oracle, version: "0.1.0", erlc_paths: ["src"]]
end
EX
# Each section names one function and arity. A call begins with a remote invocation
# or apply. Continuation lines belong to the same Elixir expression.
awk -v entries="$out/entries.txt" '
  function fail(message) {
    print FILENAME ":" FNR ": " message >"/dev/stderr"
    failed = 1
    exit 1
  }
  function flush() {
    if (call == "") return
    # A set result is a map. Compare all its pairs in term order, since
    # OTP can enumerate atom keys in VM creation order.
    if (entry ~ /^sets__(add_element|del_element|filter|from_list|intersection|subtract|union)__/)
      call = ":lists.sort(:maps.to_list(" call "))"
    # Keep map inspection in the survey. VM atom creation order can
    # differ even for two builds of the same program.
    options = entry ~ /^(proplists__to_map__1|translation_effects__map_ops__2|uri_string__parse__1)$/ ? ", custom_options: [sort_maps: true]" : ""
    print "    IO.inspect(" call options ")"
    call = ""
    count++
  }
  function close_entry() {
    if (!entry) return
    flush()
    if (!count) fail("empty entry " entry)
    print "  end"
  }
  BEGIN {
    print "# Erlang translation cases for the native and reference compilers."
    print "defmodule NativeOracle do"
    print "  def main do"
  }
  FILENAME == ARGV[1] {
    if (/^(#|$)/) next
    if (!/^[a-z0-9_]+__[a-z0-9_]+__[0-9]+$/ || selected[$0]++) fail("invalid or repeated entry " $0)
    print "    " $0 "()"
    next
  }
  /^\[[a-z0-9_]+__[a-z0-9_]+__[0-9]+\]$/ {
    if (!entry) {
      print "    :ok"
      print "  end"
    }
    close_entry()
    entry = substr($0, 2, length($0) - 2)
    if (seen[entry]++) fail("duplicate entry " entry)
    print entry > entries
    print ""
    print "  def " entry " do"
    count = 0
    next
  }
  /^(:|apply\()/ {
    if (!entry) fail("call outside an entry")
    flush()
    call = $0
    next
  }
  {
    if (!call) fail("unexpected continuation")
    call = call "\n" $0
  }
  END {
    if (failed) exit 1
    if (!entry) fail("empty source")
    if (!length(selected)) fail("empty manifest")
    close_entry()
    for (name in selected) if (!(name in seen)) fail("missing entry " name)
    print "end"
  }
' "$manifest" "$inputs"/*.calls >"$out/lib/native_oracle.ex"
