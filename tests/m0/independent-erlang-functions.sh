#!/usr/bin/env bash
# Use the same Erlang source as erlangTranslation, without invoking the
# Core Erlang translator or passing its output into the independent build.
set -euo pipefail
export MIX_ENV=dev HOME=$PWD
mkdir -p "$out" project/{lib,src,extra}
cp "$1" project/src/translation_basics.erl
cp "$3" project/src/translation_effects.erl
cp "$4" project/src/otp_counter.erl
cp "$5" project/lib/server_crashes.ex
cp "$6"/telemetry_{app,sup,pt,ets,handler_table,test}.erl "$6"/telemetry.hrl project/src/
if [[ $2 == rust ]]; then
  # Expose only the pinned header as an explicit local source dependency.
  # The reference build resolves the same include via its installed OTP.
  mkdir -p project/kernel/include
  cp "$7" project/kernel/include/logger.hrl
  cat >project/kernel/mix.exs <<'EX'
defmodule KernelHeaders.MixProject do
  use Mix.Project
  def project, do: [app: :kernel, version: "10.6.3"]
end
EX
  cat >project/mix.exs <<'EX'
defmodule Folding.MixProject do
  use Mix.Project
  def project do
    [app: :folding, version: "0.1.0", erlc_paths: ["extra", "src"],
     deps: [{:kernel, path: "kernel", runtime: false}]]
  end
end
EX
else
  cat >project/mix.exs <<'EX'
defmodule Folding.MixProject do
  use Mix.Project
  def project, do: [app: :folding, version: "0.1.0", erlc_paths: ["extra", "src"]]
end
EX
fi
mkdir project/include
cat >project/extra/record_fill.erl <<'ERL'
-module(record_fill).
-include_lib("kernel/include/logger.hrl").
-record(refs, {a, b, c}).
-export([distinct/0, lookup/2, location/2]).
-dialyzer({nowarn_function, unused/0}).
unused() -> unused.
location(_, _) ->
    #{mfa := MFA, file := File, line := Line} = ?LOCATION,
    {MFA, File, Line}.
lookup(Table, Key) ->
    F = fun telemetry_pt:list_for_event/2,
    F(Table, Key).
distinct() ->
    #refs{a=A, b=B, c=C} = #refs{_=make_ref()},
    {A =/= B, A =/= C, B =/= C}.
ERL
cat >project/include/definitions.hrl <<'ERL'
-ifndef(DEFINED).
-define(DEFINED, true).
-include("value.hrl").
-record(shared, {id = ?ID :: integer() | '_', value :: provider:item() | '_'}).
-define(ORIGIN, {?MODULE, ?LINE}).
-type context() :: #{event := event_name(), callback := fun((event_name()) -> ok)}.
-type event_name() :: [atom(), ...].
-export_type([context/0, event_name/0]).
-endif.
ERL
printf '%s\n' '-define(ID, 16#2A).' >project/include/value.hrl
cat >project/extra/bindings.erl <<'ERL'
-module(bindings).
-include("definitions.hrl").
-include("../include/definitions.hrl").
-export([header/0,text/0,release/0,lookup/1]).
-export([joined/1,compare/2,closure/2,reraised/1,filters/1,edge_filters/1]).
header() -> {?ORIGIN, #shared{}}.
text() ->
    {"a\n" """
      b\n
      """ "c", ?LINE}.
-if(?OTP_RELEASE > 28).
-define(BRANCH, future).
-elif(?OTP_RELEASE >= 27).
-define(BRANCH, current).
-else.
-define(BRANCH, older).
-endif.
release() -> {?OTP_RELEASE, ?BRANCH}.
lookup(R) ->
    try {R#shared.id, R#shared.value, #shared.id, #shared.value}
    catch error:{badrecord, Bad} -> {bad, Bad}
    end.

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

reraised(Kind) ->
    try wrap(Kind)
    catch C:R:S -> [{M,F,A,_}|_] = S, {C,R,M,F,A}
    end.

wrap(Kind) ->
    try fail(Kind)
    catch Class:Reason:Stack -> erlang:raise(Class, {changed, Reason}, Stack)
    end.

fail(throw) -> throw(t);
fail(exit) -> exit(e);
fail(error) -> error(r).

filters(Values) ->
    Guard = [X || X <- Values, 12 rem X =:= 0],
    Ordinary = try [X || X <- Values, remainder(X) =:= 0]
               catch error:badarith -> failed
               end,
    {Guard, Ordinary}.

remainder(X) -> 12 rem X.

edge_filters(Values) ->
    Bits = [X || X <- Values, <<(12 rem X):8>> =:= <<0>>],
    F = fun(X) -> 12 rem X end,
    Ordinary = try [X || X <- Values, F(X) =:= 0]
               catch error:badarith -> failed
               end,
    Bad = try [X || X <- Values, non_boolean(X)]
          catch error:{bad_filter, V} -> {rejected, V}
          end,
    {Bits, Ordinary, Bad}.

non_boolean(_) -> maybe_later.
ERL
cat >project/lib/entry.ex <<'EX'
defmodule AlternateCounter do
  use GenServer
  @impl true
  def init(number), do: {:ok, number * 2}
  @impl true
  def handle_call(:read, _from, state), do: {:reply, state, state}
end
defmodule Folding do
  def main do
    IO.inspect(:otp_counter.preprocessed(1))
    IO.inspect(:bindings.header())
    IO.inspect(:record_fill.location(:a, :b))
    IO.inspect({:text, :bindings.text() == {[97, 10, 98, 92, 110, 99], 10}})
    IO.inspect(:bindings.release())
    IO.inspect(:bindings.lookup({:shared, 9, :field}))
    IO.inspect(:bindings.lookup({:other, 9, :field}))
    IO.inspect(:bindings.lookup({:shared, 9}))
    IO.inspect({:telemetry_shutdown, :telemetry_app.stop(:state)})
    table = %{[:a] => [{:handler, :id, [:a], :f, :config}]}
    IO.inspect({:persist, :telemetry_pt.persist(table)})
    IO.inspect({:found, :telemetry_pt.list_for_event(table, [:a])})
    IO.inspect({:captured, :record_fill.lookup(table, [:a]) == Map.fetch!(table, [:a])})
    IO.inspect({:upgrade, :telemetry_handler_table.code_change(:old, :state, [])})
    IO.inspect({:missing, :telemetry_pt.list_for_event(table, [:b])})
    IO.inspect({:telemetry_supervisor, :telemetry_sup.init([]) ==
      {:ok, {%{strategy: :one_for_one, intensity: 1, period: 5},
             [%{id: :telemetry_handler_table, start: {:telemetry_handler_table, :start_link, []},
                restart: :permanent, shutdown: 5000, type: :worker, modules: [:telemetry_handler_table]}]}}})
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
    IO.inspect(:bindings.filters([1, 0, 3, 5, 4]))
    IO.inspect(:bindings.edge_filters([1, 0, 3, 5, 4]))
    IO.inspect(:translation_effects.caught(:throw))
    IO.inspect(:translation_effects.caught(:exit))
    IO.inspect(:translation_effects.caught(:error))
    IO.inspect(:translation_effects.rethrow(:throw))
    IO.inspect(:translation_effects.rethrow(:exit))
    IO.inspect(:translation_effects.rethrow(:error))
    IO.inspect(:translation_effects.rethrow(:none))
    IO.inspect(:bindings.reraised(:throw))
    IO.inspect(:bindings.reraised(:exit))
    IO.inspect(:bindings.reraised(:error))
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

  def server do
    {:ok, pid} = :otp_counter.start(5)
    :ok = :otp_counter.bump(pid, 4)
    IO.inspect(GenServer.call(pid, :manual))
    :ok = :otp_counter.pause(pid)
    :ok = GenServer.cast(pid, {:add, 5})
    IO.inspect({:suspended, :otp_counter.state(pid)})
    :ok = :otp_counter.resume(pid)
    IO.inspect({:resumed, :sys.get_state(pid)})
    IO.inspect(:otp_counter.read(pid))
    IO.inspect(GenServer.call(pid, :thrown))
    IO.inspect(:otp_counter.read(pid))
    :ok = :otp_counter.pause(pid)
    IO.inspect({:replaced, :otp_counter.replace(pid, 7)})
    IO.inspect({:read_back, :sys.get_state(pid)})
    :ok = :otp_counter.resume(pid)
    IO.inspect(GenServer.stop(pid))
    {:ok, outside} = :gen_server.start({:global, :outside}, :otp_counter, 7, [])
    ^outside = :global.whereis_name(:outside)
    7 = :gen_server.call({:global, :outside}, :read)
    :ok = :gen_server.stop({:global, :outside})
    :undefined = :global.whereis_name(:outside)
    IO.puts("global released")
    {:ok, first} = :otp_counter.select(true, 7)
    {:ok, second} = :otp_counter.select(false, 7)
    IO.inspect({GenServer.call(first, :read), :otp_counter.read(second)})
    :ok = GenServer.stop(first)
    :ok = :gen_server.stop(second)
  end

  def messages do
    ref = make_ref()
    expected = {[:alpha, :beta], ref, %{value: 42}, %{tag: :event}}
    sent = :telemetry_test.handle_event([:alpha, :beta], %{value: 42}, %{tag: :event},
      %{dest_pid: self(), ref: ref})
    delivered = receive do
      message -> message === expected
    after
      0 -> false
    end
    IO.inspect({:event, sent === expected, delivered})
    IO.inspect({:refs, :record_fill.distinct()})
    table = :ets.new(:events, [:set])
    IO.inspect({:empty, :ets.match_object(table, :_)})
    row = {:handler, :id, [:alpha, :beta], :f, :config}
    true = :ets.insert(table, row)
    IO.inspect({:all_events, :telemetry_ets.list_by_prefix(table, []) == [row]})
    IO.inspect({:prefix, :telemetry_ets.list_by_prefix(table, [:alpha]) == [row]})
    IO.inspect({:exact, :telemetry_ets.list_by_prefix(table, [:alpha, :beta]) == [row]})
    IO.inspect({:long, :telemetry_ets.list_by_prefix(table, [:alpha, :beta, :gamma])})
    IO.inspect({:miss, :telemetry_ets.list_by_prefix(table, [:beta])})
    IO.inspect({:repeated, :ets.match_object(table, {:handler, :"$1", :_, :"$1", :_})})
    same = {:handler, :id, [:alpha, :beta], :id, :config}
    true = :ets.insert(table, same)
    IO.inspect({:same, :ets.match_object(table, {:handler, :"$1", :_, :"$1", :_}) == [same]})
    true = :ets.delete(table)
    IO.inspect({:deleted, :telemetry_ets.list_by_prefix(table, [])})
    IO.inspect(:translation_effects.echo(42))
    IO.inspect(:translation_effects.echo(:accepted))
    IO.inspect(:translation_effects.echo({:inner, 7}))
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
      jq -e '.original == {} and .original_macro_expansions == {} and
        .unmeasured_macro_functions == [] and
        (.functions | has("record_fill.lookup/2") and has("telemetry_pt.list_for_event/2") and
          has("telemetry_handler_table.code_change/3"))' "$target/reachability.json" >/dev/null
      build_independent_program "$target"
      env -i PATH=/unavailable "$target/target/debug/exnative-application" >"$out/$target"
      ;;
    *) exit 2 ;;
  esac
  grep -Fx '{:otp_counter, {5, 42}, 45, :current}' "$out/$target"
  grep -Fx '{{:bindings, 6}, {:shared, 42, :undefined}}' "$out/$target"
  grep -Fx '{:text, true}' "$out/$target"
  grep -Fx '{28, :current}' "$out/$target"
  grep -Fx '{9, :field, 2, 3}' "$out/$target"
  grep -Fx '{:bad, {:other, 9, :field}}' "$out/$target"
  grep -Fx '{:bad, {:shared, 9}}' "$out/$target"
  grep -Fx '{:telemetry_shutdown, :ok}' "$out/$target"
  grep -Fx '{:persist, :error}' "$out/$target"
  grep -Fx '{:found, [{:handler, :id, [:a], :f, :config}]}' "$out/$target"
  grep -Fx '{:missing, []}' "$out/$target"
  grep -Fx '{:telemetry_supervisor, true}' "$out/$target"
  grep -Fx "{:captured, true}" "$out/$target"
  grep -Fx '{{:record_fill, :location, 2}, ~c"extra/record_fill.erl", 8}' "$out/$target"
  grep -Fx "{:upgrade, {:ok, :state}}" "$out/$target"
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
  grep -Fx '{[1, 3, 4], :failed}' "$out/$target"
  grep -Fx '{[1, 3, 4], :failed, {:rejected, :maybe_later}}' "$out/$target"
  grep -Fx '{:ok, :thrown}' "$out/$target"
  grep -Fx '{:exit, :gone}' "$out/$target"
  grep -Fx '{:error, :broken}' "$out/$target"
  grep -Fx "{:throw, {:wrapped, :t}}" "$out/$target"
  grep -Fx "{:exit, {:wrapped, :e}}" "$out/$target"
  grep -Fx "{:error, {:wrapped, :r}}" "$out/$target"
  grep -Fx ":fine" "$out/$target"
  grep -Fx "{:throw, {:changed, :t}, :bindings, :fail, 1}" "$out/$target"
  grep -Fx "{:exit, {:changed, :e}, :bindings, :fail, 1}" "$out/$target"
  grep -Fx "{:error, {:changed, :r}, :bindings, :fail, 1}" "$out/$target"
  test "$(grep -c -Fx true "$out/$target")" = 2
done

if [[ $2 == oracle ]];then
  (cd project && mix run --no-start --no-compile -e 'Folding.messages()') >"$out/messages"
else
  exn emit-rust project --entry Folding.messages/0 --actor --out-dir messages
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == [] and
    (.functions | has("telemetry_ets.list_by_prefix/2") and
      has("telemetry_test.handle_event/4") and
      has("telemetry_ets.match_pattern_for_prefix/1")) and
    (.functions | has("record_fill.distinct/0") and (has("record_fill.unused/0") | not)) and
    (.adapters | has("ets.match_object/2"))' messages/reachability.json >/dev/null
  build_independent_program messages
  env -i PATH=/unavailable messages/target/debug/exnative-application >"$out/messages"
fi
grep -Fx "{:echoed, 42}" "$out/messages"
grep -Fx "{:echoed, :accepted}" "$out/messages"
grep -Fx "{:echoed, {:inner, 7}}" "$out/messages"
grep -Fx '{:left, {:other, 1}}' "$out/messages"
grep -Fx '{:all_events, true}' "$out/messages"
grep -Fx '{:prefix, true}' "$out/messages"
grep -Fx '{:exact, true}' "$out/messages"
grep -Fx '{:long, []}' "$out/messages"
grep -Fx '{:miss, []}' "$out/messages"
grep -Fx '{:repeated, []}' "$out/messages"
grep -Fx "{:refs, {true, true, true}}" "$out/messages"
grep -Fx "{:event, true, true}" "$out/messages"
grep -Fx "{:empty, []}" "$out/messages"
grep -Fx "{:same, true}" "$out/messages"
grep -Fx "{:deleted, []}" "$out/messages"

# A server defined and started in Erlang handles requests from both
# languages. Compare every worker count to the same pinned reference.
if [[ $2 == oracle ]]; then
  (cd project && mix run --no-start --no-compile -e 'Folding.server()') >server.expected
  for workers in 1 2 4; do
    cp server.expected "$out/server-$workers"
  done
else
  exn emit-rust project --entry Folding.server/0 --actor --out-dir server
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == [] and
    (.functions | has("otp_counter.start_selected/2") and has("otp_counter.init/1") and has("AlternateCounter.init/1")) and
    (.adapters | has("gen_server.start/3") and has("gen_server.reply/2") and
      has("sys.replace_state/3") and has("sys.suspend/1") and has("sys.get_state/2") and has("sys.resume/2") and has("sys.get_state/1") and
      has("gen_server.cast/2") and has("gen_server.call/2"))' server/reachability.json >/dev/null
  build_independent_program server
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" server/target/debug/exnative-application >"$out/server-$workers"
  done
fi
for workers in 1 2 4; do
  diff -u <(printf '9\n{:suspended, 9}\n{:resumed, 14}\n14\n15\n16\n{:replaced, 23}\n{:read_back, 23}\n:ok\nglobal released\n{7, 14}\n') "$out/server-$workers"
done

# The call failure and a separately installed monitor must both carry
# the server exception and its stack. The runtimes print different crash
# reports. Compare the observed terms and check the native report separately.
if [[ $2 == oracle ]]; then
  (cd project && mix run --no-start --no-compile -e 'Logger.configure(level: :none); ServerCrashes.run()') >failure.expected
  for workers in 1 2 4; do
    cp failure.expected "$out/failure-$workers"
  done
else
  exn emit-rust project --entry ServerCrashes.run/0 --actor --out-dir failure
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == []' failure/reachability.json >/dev/null
  build_independent_program failure
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" failure/target/debug/exnative-application \
      >"$out/failure-$workers" 2>"report-$workers"
    grep -Fx 'GenServer :test_server terminating' "report-$workers"
    grep -F '%RuntimeError{message: "attempted to call GenServer :test_server but no handle_call/3 clause was provided"}' "report-$workers"
    grep -Fx 'State: :ready' "report-$workers"
  done
fi

# A stack has to belong to the current handler. A previously caught
# stack has the right Rust layout but describes a different failure.
if [[ $2 == rust ]]; then
  # Fail closed rather than silently discarding registration or options.
  cat > unsupported.ex <<'EX'
defmodule Unsupported do
  def init(n), do: {:ok, n}
  def invalid_name, do: :gen_server.start({:invalid, :outside}, __MODULE__, 7, [])
  def options, do: :gen_server.start(__MODULE__, 7, [debug: [:trace]])
  def arity, do: :gen_server.stop(:missing, :normal)
end
EX
  for entry in invalid_name options arity; do
    if exn check unsupported.ex --actor --entry "Unsupported.$entry/0" >stdout 2>stderr; then
      echo "unexpected acceptance of gen_server $entry" >&2
      exit 1
    fi
    case $entry in
      invalid_name) grep -F 'expected a local gen_server registration' stderr ;;
      options) grep -F 'gen_server startup accepts an optional timeout' stderr ;;
      arity) grep -F 'gen_server.stop/2' stderr ;;
    esac
  done

  cat > trace.ex <<'EX'
defmodule Trace do
  def stale do
    try do
      throw(:first)
    catch
      :throw, _ ->
        prior = __STACKTRACE__
        try do
          throw(:second)
        catch
          :throw, reason -> :erlang.raise(:throw, reason, prior)
        end
    end
  end

  def fabricated do
    try do
      throw(:first)
    catch
      :throw, reason -> :erlang.raise(:throw, reason, [])
    end
  end
end
EX
  for entry in stale fabricated; do
    for target in native actor; do
      if exn check trace.ex "--$target" --entry "Trace.$entry/0" >stdout 2>stderr; then
        echo "unexpected acceptance of $entry stack on $target" >&2
        exit 1
      fi
      grep -F 'erlang.raise/3 requires the current caught stacktrace' stderr
    done
  done
fi
