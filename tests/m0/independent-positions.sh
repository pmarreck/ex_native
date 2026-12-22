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
config :my_app, :handler, MyApp.Handler
config :my_app, :bounds, [MyApp.Handler, Zulu.Missing]
config :my_app, :alternate, Missing.Default
EX
fixture=${1:-$(dirname "$0")/positions.ex}
cp "$fixture" positions/lib/main.ex
cp "$(dirname "$fixture")/positions-order.ex" positions/lib/order.ex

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
  # Sorting uses the full atom name. Equal atoms have distinct source
  # sites even though calling either one prints the same output.
  selected Order.unique '[[5,25]]'
  rejected Order.second Missing.Late late
  selected Order.last_sorted '[[5,40]]'
  rejected Order.first_sorted Missing.Late late
  selected Order.combined '[[5,25]]'
  selected Order.descending '[[5,40]]'
  selected Order.printed '[]'
  rejected Order.uncertain unknown late
  selected Order.known '[]' '[[19,42]]'
  selected Order.replaced '[]' '[[23,57]]'
  selected Order.highest '[[5,25]]'
  selected Order.last_equal '[[5,40]]'
  rejected Order.smallest Missing.Late late
  selected Order.low '[[11,27]]'
  rejected Order.high Zulu.Missing bounds
  selected Order.low_printed '[]'
  rejected Order.changing unknown late
  # An indexed call can consume a configured list directly. The
  # default still runs even if the list supplies the callback.
  selected Order.indexed '[[5,40]]'
  rejected Order.indexed_bad Missing.Late late
  selected Order.numbered '[[5,40]]'
  rejected Order.fetched_bad Missing.Late late
  selected Order.fetched_copy '[[5,25]]'
  selected Order.skipped '[[5,25]]'
  rejected Order.used Missing.Default alternate
  rejected Order.dynamic Missing.Late late
  selected Order.fetched_data '[]'
  selected Order.eager '[[5,25]]'
  rejected Order.selected_write unknown late
  # A forwarding getter and fixed-size views retain the same bounds.
  # The default is still reachable after shortening the list.
  selected Order.early '[[5,25]]'
  selected Order.direct '[[5,40]]'
  selected Order.tail_default '[[5,40]]'
  selected Order.reverse_default '[[5,25]]'
  selected Order.dropped_default '[[5,25]]'
  selected Order.taken_default '[[5,40]]'
  rejected Order.tail_outside Missing.Default alternate
  rejected Order.reverse_outside Missing.Default alternate
  rejected Order.taken_outside Missing.Default alternate
  rejected Order.shortened Missing.Default alternate
  # Empty alternatives have no element to mark. They still make the
  # default reachable, including through a local, a helper and a view.
  rejected Order.either Missing.Default alternate
  rejected Order.either_bound Missing.Default alternate
  rejected Order.either_called Missing.Default alternate
  rejected Order.either_reversed Missing.Default alternate
  rejected Order.either_longer Missing.Default alternate
  selected Order.both_ok '[[5,25]]'
  selected Order.either_valid '[[5,25],[10,27]]'
  # Deduplication keeps the first physical occurrence in logical order.
  selected Order.known_unique '[[5,25]]'
  selected Order.unique_reverse '[[5,40]]'
  selected Order.unique_cut '[[5,25]]'
  rejected Order.unique_out Missing.Default alternate
  rejected Order.unique_dropped Missing.Default alternate
  rejected Order.unique_written Missing.Default alternate
  # Endpoints evaluate defaults eagerly, but a known nonempty list
  # never selects one. Both arms matter for length, even for non-atoms.
  selected Order.first_default '[[5,25]]'
  selected Order.reversed_last '[[5,25]]'
  rejected Order.maybe_empty Missing.Default alternate
  selected Order.last_distinct '[[5,40]]'
  rejected Order.take_none Missing.Default alternate
  selected Order.first_slice '[[5,25]]'
  selected Order.first_distinct '[[5,25]]'
  rejected Order.changed_endpoint Missing.Default alternate
  rejected Order.empty_endpoint Missing.Default alternate
  selected Order.short_endpoint '[[5,40]]'
  selected Order.switched_endpoint '[[5,25],[10,27]]'
  rejected Order.either_ints Missing.Default alternate
  rejected Order.either_text Missing.Default alternate
  selected Order.short_choice '[[5,25]]'
  rejected Order.many_drops Missing.Default alternate
  # The output index counts across both operands. Source positions
  # still refer to the original configuration rows.
  selected Order.right_good '[[3,41]]'
  rejected Order.right_bad Missing.Raw reverse
  rejected Order.right_bad_neg Missing.Raw reverse
  selected Order.left_good '[[5,25]]'
  rejected Order.left_bad Missing.Late late
  selected Order.list_first '[[5,25]]'
  selected Order.list_last '[[3,41]]'
  selected Order.join_good '[[5,25]]'
  rejected Order.join_bad Missing.Late late
  selected Order.join_empty '[[5,25]]'
  selected Order.join_empty_right '[[5,40]]'
  selected Order.append_good '[[5,25]]'
  rejected Order.append_bad Missing.Raw reverse
  selected Order.append_last '[[3,41]]'
  selected Order.second_list_last '[[3,41]]'
  rejected Order.second_list_first Missing.Raw reverse
  selected Order.concat_eager '[[3,41]]'
  rejected Order.result_outside Missing.Default alternate
  rejected Order.literal_before Missing.Raw reverse
  rejected Order.written_right Missing.Other reverse
  selected Order.slice_good '[[3,41]]'
  rejected Order.slice_bad Missing.Raw reverse
  rejected Order.folded_bad Missing.Late late
  # A direct helper can permute its inputs. Check both the relative
  # positions and the aliases that remain ordinary data.
  selected Order.forwarded_first '[[5,25]]'
  selected Order.forwarded_last '[[3,41]]'
  rejected Order.forwarded_bad Missing.Raw reverse
  rejected Order.forwarded_bad_enum Missing.Raw reverse
  rejected Order.variable_left Missing.Raw reverse
  rejected Order.variable_right Missing.Late late
  selected Order.shifted_good '[[5,25]]'
  rejected Order.shifted_bad Missing.Raw reverse
  rejected Order.unknown_right unknown reverse
  selected Order.safe_written '[]' '[[170,60]]'
  selected Order.literal_head '[]'
  selected Order.literal_direct '[]'
  rejected Order.written_in_left Missing.Other reverse
  rejected Order.chain_overflow Missing.Late late
  rejected Order.alias_first Missing.Default alternate
  rejected Order.alt_literal Missing.Late late
  selected Order.appended_data '[]'
  selected Order.raised '[]'
  # Follow ordinary helpers through reassigned and reordered operands.
  # Each call gets its own argument positions, including the dynamic write.
  selected Order.wrap_first '[[5,25]]'
  rejected Order.flip_missing Missing.Raw reverse
  selected Order.flip_good '[[5,25]]'
  selected Order.let_first '[[5,25]]'
  selected Order.suffix_last '[[3,41]]'
  selected Order.tag_good '[[3,41]]'
  rejected Order.tag_missing Missing.Raw reverse
  rejected Order.wrap_write unknown reverse
  # Evaluate arguments before a getter in the helper. A snapshot
  # already taken by the caller keeps the previous configuration.
  rejected Order.indirect_bad Missing.Written reverse
  rejected Order.redirected_bad Missing.Written reverse
  rejected Order.direct_bad Missing.Written reverse
  selected Order.saved_before_write '[[3,41]]'
  selected Order.direct_saved '[[3,41]]'
  selected Order.valid_after_write '[]' '[[240,60]]'
  rejected Order.tagged_missing Missing.Late late
  selected Order.literal_data '[]'
  selected Order.wrapped_ordinary '[]'
  selected Order.skip_inactive '[[5,25]]'
  rejected Order.skip_active Missing.Late late
  rejected Order.duplicate_bad Missing.Raw reverse
  selected Order.duplicate_ok '[[3,41]]'
  # Counts are relative to the current list. Negative counts select
  # from the end without changing the order of the retained rows.
  selected taken '[[2,25]]'
  rejected taken_bad Missing.Raw mods
  selected taken_wide '[[4,58]]'
  selected taken_data '[]'
  selected dropped '[[2,25]]'
  rejected dropped_bad Missing.Raw mods
  rejected dropped_unknown Missing.Raw mods
  selected sliced '[[3,41]]'
  rejected sliced_write unknown mods
  # Reversing, consuming a tail and reversing again each change
  # which physical row will be invoked. Ordinary data stays unmarked.
  selected turned '[[3,41]]'
  rejected turned_bad Missing.Raw mods
  selected turned_twice '[[2,25]]'
  selected turned_tail '[[2,25]]'
  rejected tail_turned Missing.Raw mods
  selected turned_data '[]'
  selected copied '[[2,25]]'
  rejected copied_bad Missing.Raw mods
  rejected turned_unknown unknown mods
  selected turned_fetch '[[4,58]]'
  # Only the second field of a successful Enum.fetch result can be
  # invoked. Keep the chosen row through a helper and a scalar store.
  selected fetched '[[2,25]]'
  rejected fetched_bad Missing.Raw mods
  selected fetched_data '[]'
  rejected fetched_middle Missing.Middle triple
  selected fetched_same '[[6,40]]'
  selected fetched_missing '[]'
  rejected fetched_index Missing.Raw mods
  selected fetched_write '[]' '[[421,42]]'
  selected fetched_good '[]' '[[430,43]]'
  selected fetched_unused '[]' '[[434,28]]'
  rejected fetched_dynamic unknown handler
  rejected fetched_late unknown handler
  rejected fetched_cons unknown handler
  rejected fetched_reverse unknown handler
  rejected fetched_other_call Missing.Later handler
  selected fetched_direct '[]' '[[447,43]]'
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
