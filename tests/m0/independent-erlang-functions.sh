#!/usr/bin/env bash
# Use the same Erlang source as erlangTranslation, without invoking the
# Core Erlang translator or passing its output into the independent build.
set -euo pipefail
export MIX_ENV=dev HOME=$PWD
mkdir -p "$out" project/{lib,src,extra}
cp "$1" project/src/translation_basics.erl
cp "$3" project/src/translation_effects.erl
cat >project/mix.exs <<'EX'
defmodule Folding.MixProject do
  use Mix.Project
  def project, do: [app: :folding, version: "0.1.0", erlc_paths: ["extra", "src"]]
end
EX
cat >project/extra/bindings.erl <<'ERL'
-module(bindings).
-export([joined/1,compare/2,closure/2]).

joined(N) ->
    Value = case N of
        0 -> A = zero, B = 5, first;
        X -> A = other, B = X + 1, second
    end,
    {Value, A, B}.

compare(X,Y) ->
    case Y of X -> same; _ -> different end.

closure(X,Y) ->
    F = fun(N) when N > Y -> X + N; (_) -> X end,
    {F(3), F(8)}.
ERL
cat >project/lib/entry.ex <<'EX'
defmodule Folding do
  def main do
    tree = {4, {2, :b, {1, :a, nil, nil}, {4, :d, {3, :c, nil, nil}, nil}}}
    IO.inspect(:gb_trees.lookup(0, {0, nil}))
    IO.inspect(:gb_trees.lookup(1, tree))
    IO.inspect(:gb_trees.lookup(2.0, tree))
    IO.inspect(:gb_trees.lookup(3, tree))
    IO.inspect(:gb_trees.lookup(5, tree))
    IO.inspect(:gb_trees.to_list(tree))
    IO.inspect(:gb_trees.to_list({0, nil}))
    set = %{1 => [], :a => []}
    IO.inspect({:member, :sets.is_element(1, set), :sets.is_element(1.0, set),
                :sets.is_element(:a, set), :sets.is_element(:a, %{})})
    IO.inspect({:leap, :calendar.is_leap_year(1900), :calendar.is_leap_year(2000)})
    IO.inspect({:valid, :calendar.valid_date({0, 2, 29}), :calendar.valid_date(-1, 1, 1),
                :calendar.valid_date({2023, 2, 29}), :calendar.valid_date({2024, 13, 1})})
    IO.inspect(:calendar.last_day_of_the_month(2000, 2))
    IO.inspect(:calendar.date_to_gregorian_days({2024, 2, 29}))
    IO.inspect(:calendar.gregorian_days_to_date(0))
    IO.inspect(:calendar.day_of_the_week({1970, 1, 1}))
    IO.inspect(:calendar.iso_week_number({2016, 1, 1}))
    IO.inspect(:calendar.iso_week_number({2019, 12, 30}))
    IO.inspect(:calendar.seconds_to_daystime(-1))
    IO.inspect(:calendar.seconds_to_daystime(-86_400))
    IO.inspect(:calendar.datetime_to_gregorian_seconds({{2024, 2, 29}, {12, 30, 0}}))
    IO.inspect(:calendar.gregorian_seconds_to_datetime(63_871_000_000))
    IO.inspect(:translation_basics.classify(-3))
    IO.inspect(:translation_basics.sum([2, 3, 4]))
    IO.inspect(:translation_basics.tally([1, 5, 9, 2], 4))
    IO.inspect(:translation_basics.tally([3, 8], 0))
    IO.inspect(:translation_basics.safe_div(7, 0))
    IO.inspect(:translation_basics.squares([1, 2, 3, 4]))
    IO.inspect(:bindings.joined(0))
    IO.inspect(:bindings.joined(6))
    IO.inspect(:bindings.compare(:a, :a))
    IO.inspect(:bindings.compare(:a, :b))
    IO.inspect(:bindings.closure(20, 5))
    IO.inspect(:translation_effects.caught(:throw))
    IO.inspect(:translation_effects.caught(:exit))
    IO.inspect(:translation_effects.caught(:error))
    IO.inspect(:translation_effects.strict({:ok, 23}))
    IO.inspect(:translation_effects.sign(-1))
    IO.inspect(:translation_effects.counter([1, 2, 3]))
    IO.inspect(:translation_effects.key_lookup(:k, %{k: 9}))
    IO.inspect(:translation_effects.map_ops(%{count: 4}, :key) == %{count: 5, extra: [:key], key: 1})
    IO.inspect(:translation_effects.map_ops(%{}, :key) == %{extra: [:key], key: 1, seen: true})
    IO.inspect(:translation_effects.decode(<<3, "abcde">>))
    IO.inspect(:translation_effects.decode(<<255, 2>>))
    IO.inspect(:translation_effects.maybe_sum(4, 5))
    IO.inspect(:translation_effects.dynamic(:erlang, :abs, [-3]))
    IO.inspect(:translation_effects.bits(<<1, 2, 3>>))
    IO.inspect(:translation_effects.nested([2, 3]))
  end

  def messages do
    IO.inspect(:translation_effects.mailbox(3))
    IO.inspect(:translation_effects.nap(0))
    IO.inspect(:translation_effects.drain(3))
    IO.inspect(:translation_effects.flush_first(:wanted))
    IO.inspect(:translation_effects.pick(6, 0))
  end
end
EX
if [[ $2 == oracle ]]; then
  (cd project && mix compile)
fi
for target in native actor; do
  case $2 in
    oracle) (cd project && mix run --no-start --no-compile -e 'Folding.main()') >"$out/$target" ;;
    rust)
      exn emit-rust project "--$target" --out-dir "$target"
      cargo build --manifest-path "$target/Cargo.toml" --offline --frozen
      env -i PATH=/unavailable "$target/target/debug/exnative-application" >"$out/$target"
      ;;
    *) exit 2 ;;
  esac
  grep -Fx '{:result, {2, 3}}' "$out/$target"
  grep -Fx '{:result, :none}' "$out/$target"
  grep -Fx '{:second, :other, 7}' "$out/$target"
  grep -Fx '{2015, 53}' "$out/$target"
  grep -Fx '{2020, 1}' "$out/$target"
  grep -Fx '{-1, {23, 59, 59}}' "$out/$target"
  grep -Fx '{:member, true, false, true, false}' "$out/$target"
  grep -Fx '{:value, :b}' "$out/$target"
  grep -Fx '[{1, :a}, {2, :b}, {3, :c}, {4, :d}]' "$out/$target"
  grep -Fx ':different' "$out/$target"
  grep -Fx '{20, 28}' "$out/$target"
  grep -Fx '{:ok, :thrown}' "$out/$target"
  grep -Fx '{:exit, :gone}' "$out/$target"
  grep -Fx '{:error, :broken}' "$out/$target"
  test "$(grep -c -Fx true "$out/$target")" = 2
done

if [[ $2 == oracle ]];then
  (cd project && mix run --no-start --no-compile -e 'Folding.messages()') >"$out/messages"
else
  exn emit-rust project --entry Folding.messages/0 --actor --out-dir messages
  cargo build --manifest-path messages/Cargo.toml --offline --frozen
  env -i PATH=/unavailable messages/target/debug/exnative-application >"$out/messages"
fi
grep -Fx '{:left, {:other, 1}}' "$out/messages"
