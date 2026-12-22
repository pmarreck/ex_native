#!/usr/bin/env bash
set -euo pipefail

# A missing module can be ordinary data before or after the chosen
# receiver. A recursive walk, however, reaches every remaining position.
mkdir -p positions/{lib,config}
cat >positions/mix.exs <<'EX'
defmodule MyApp.MixProject do
  use Mix.Project
  def project, do: [app: :my_app, version: "0.1.0"]
end
EX
cat >positions/config/config.exs <<'EX'
import Config
config :my_app, :mods, [MyApp.Handler, Missing.Raw]
config :my_app, :reverse, [Missing.Raw, MyApp.Handler]
config :my_app, :triple, [Missing.First, Missing.Middle, MyApp.Handler]
config :my_app, :late, [MyApp.Handler, MyApp.Handler, Missing.Late]
config :my_app, :same, [MyApp.Handler, MyApp.Handler, MyApp.Handler]
config :my_app, :pairs, handler: Missing.First, label: Missing.Ignore, handler: MyApp.Handler, handler: Missing.Third
config :my_app, :conditional, handler: Missing.Start, handler: MyApp.Handler, handler: MyApp.Handler
config :my_app, :both, handler: MyApp.Handler, handler: MyApp.Handler
EX
cp "${1:-$(dirname "$0")/positions.ex}" positions/lib/main.ex

selected() {
  exn explain-reachability positions --"$target" --entry "MyApp.$1/0" |
    jq -e --argjson config "$2" --argjson written "${3:-[]}" '
      [.source_aliases[] | select(.receiver_argument or .config_receiver)] as $sites |
      all($sites[]; .atom == "Elixir.MyApp.Handler") and
      ([$sites[] | select(.config_receiver) | [.line,.column]] | sort) == $config and
      ([$sites[] | select(.receiver_argument) | [.line,.column]] | sort) == $written'
}
rejected() {
  if exn check positions --"$target" --entry "MyApp.$1/0" --diagnostics json >stdout 2>stderr; then
    echo "accepted an unavailable receiver in $1 ($target)" >&2
    exit 1
  fi
  tail -n1 stderr | jq -e --arg module "$2" --arg key "$3" '
    .code == "EXN-CONFIG-MODULE" and
    (.message | startswith((if $module == "unknown" then "An application write computes a module for"
      elif $module == "runtime" then "config/runtime.exs computes a module for"
      else "configuration names module " + $module end) + "\n(config :my_app, :" + $key + ")"))'
}
for target in native actor; do
  # Each branch must replace the missing handler before the final read.
  # The :maps calls evaluate bad_map last and leave its handler installed.
  selected strict_operands '[]' '[[165,54],[165,76]]'
  rejected predicate_last Missing.Final 'pairs, key path [:handler]'
  rejected put_last Missing.Final 'pairs, key path [:handler]'
  # A strict operator evaluates both operands, even when the result
  # is printed and discarded. A short-circuit can skip the last write.
  selected scalar_operands '[]' '[[165,54],[165,76]]'
  rejected sum_last Missing.Final 'pairs, key path [:handler]'
  rejected compare_last Missing.Final 'pairs, key path [:handler]'
  rejected lazy_write Missing.Third 'pairs, key path [:handler]'
  # When the write can be skipped, both the original keyword order
  # and the order in the replacement remain observable.
  rejected missing_first Missing.Start 'conditional, key path [:handler]'
  selected valid_last '[[8,88]]' '[[365,60]]'
  selected both_first '[[9,33]]' '[[366,53]]'
  selected both_last '[[9,57]]' '[[366,77]]'
  selected both_directions '[[9,33],[9,57]]' '[[366,53],[366,77]]'
  # A lookup captures its input before the default runs, even on a hit.
  # The fallback write affects later calls, never the current receiver.
  for entry in inline_get inline_raw before_get later_get; do
    selected "$entry" '[]' '[[165,54],[165,76]]'
  done
  selected inline_kw '[]' '[[165,54]]'
  rejected after_get Missing.Third 'pairs, key path [:handler]'
  rejected after_fall Missing.Third 'pairs, key path [:handler]'
  rejected after_kw Missing.First 'pairs, key path [:handler]'
  # A computed second key can also be :handler. A first lookup
  # uses only the earlier value. Map.new keeps the last match and a
  # comprehension visits them all. Preserve both source locations
  # even though they contain the same atom.
  selected computed_first '[]' '[[165,54]]'
  for entry in computed_last computed_bound computed_all before_map before_find; do
    selected "$entry" '[]' '[[165,54],[165,76]]'
  done
  # Both key expressions write :pairs. The Erlang calls read the new
  # rows above. Elixir evaluates the map first and sees the startup value.
  for entry in after_map after_find; do
    rejected "$entry" Missing.Third "pairs, key path [:handler]"
  done
  # The first :handler and the last :label hide the computed key
  # from both reads. Swapping the keys exposes the missing module.
  selected mixed '[]' '[[203,54],[203,102]]'
  rejected inverted Missing.Exposed "pairs, key path [:handler]"
  selected together '[]' '[[165,54],[165,76]]'
  selected reverse_first '[]' '[[220,49],[220,76]]'
  selected reverse_last '[]' '[[220,76]]'
  selected good_second '[[3,41]]'
  for entry in last_of_tail hidden_third via_rest via_walk_last; do
    selected "$entry" '[[4,58]]'
  done
  selected same '[[6,40]]'
  exn emit-rust positions --"$target" --entry MyApp.same/0 --out-dir "same-$target"
  jq -e '[.[] | select(.config_path == ["my_app", "same"]) |
      [.role, .column, .config_receiver]] | sort ==
      [["config",25,false], ["config",40,true], ["config",55,false]]' \
    "same-$target/source-aliases.json"
  selected walk_same '[[6,25],[6,40],[6,55]]'
  selected w_past '[]' '[[39,51]]'
  selected w_skip_three '[]' '[[51,57]]'
  selected w_late '[]' '[[55,71]]'
  for entry in kw_second kw_direct kw_helper; do
    selected "$entry" '[[7,81]]'
  done
  for entry in kw_walk kw_third kw_last; do
    rejected "$entry" Missing.Third 'pairs, key path [:handler]'
  done
  rejected bad_second Missing.Raw mods
  for entry in middle_of_tail via_second via_walk; do
    rejected "$entry" Missing.Middle triple
  done
  rejected via_walk_missing Missing.Late late
  rejected w_skip_bad Missing.Last mods
  rejected w_skip_unknown unknown mods
  selected after_store '[]' '[[67,74]]'
  selected each_write '[]' '[[87,56]]'
  rejected after_bad Missing.Selected mods
  rejected after_unknown unknown mods
  rejected optional_store Missing.Raw mods
  # The base clause reads the value installed by the previous iteration.
  rejected inside Missing.Inside mods
  rejected after_via Missing.Selected mods
  rejected mutual Missing.Raw mods
  selected mutual_ok '[]' '[[130,56],[135,56]]'
  rejected except Missing.Rescue mods
  selected except_ok '[]' '[[148,58]]'
  rejected early Missing.Raw mods
  # Zero iterations preserve the startup receiver. Later iterations
  # replace it with a distinct source occurrence of the same atom.
  exn explain-reachability positions --"$target" --entry MyApp.choose/0 |
    jq -e '[.source_aliases[] | select(.config_receiver or .receiver_argument) |
        [.line, .column, .atom, .config_receiver, .receiver_argument]] | sort ==
        [[3,41,"Elixir.MyApp.Handler",true,false], [112,59,"Elixir.MyApp.Handler",false,true]]'
done

# Unlike the compile-time literal above, one occurrence now depends on
# the environment. Only the operation selecting it needs a closed set.
cat >positions/config/runtime.exs <<'EX'
import Config
config :my_app, :conditional, handler: String.to_atom(System.get_env("USER_HANDLER", "Elixir.MyApp.Handler")), handler: MyApp.Handler
EX
for target in native actor; do
  selected valid_last '[[2,121]]' '[[365,60]]'
  rejected missing_first runtime 'conditional, key path [:handler]'
done
cat >positions/config/runtime.exs <<'EX'
import Config
config :my_app, :conditional, handler: MyApp.Handler, handler: String.to_atom(System.get_env("USER_HANDLER", "Elixir.MyApp.Handler"))
EX
for target in native actor; do
  selected missing_first '[[2,40]]' '[[365,60]]'
  rejected valid_last runtime 'conditional, key path [:handler]'
done
