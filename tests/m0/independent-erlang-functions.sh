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
cp "$6" project/lib/monitored_stop.ex
cp "$7"/telemetry.erl "$7"/telemetry_{app,sup,pt,ets,handler_table,test}.erl "$7"/telemetry.hrl project/src/
if [[ $2 == rust ]]; then
  # Expose only the pinned header as an explicit local source dependency.
  # The reference build resolves the same include via its installed OTP.
  mkdir -p project/kernel/include
  cp "$8" project/kernel/include/logger.hrl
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
cat >project/extra/failed_server.erl <<'ERL'
-module(failed_server).
-behaviour(gen_server).
-export([init/1, handle_call/3, handle_cast/2]).
init(State) -> {ok, State}.
handle_call(fail, _From, _State) -> erlang:error(failed);
handle_call(detail, _From, _State) -> erlang:error({failed, 42});
handle_call(other, _From, _State) -> erlang:error(other);
handle_call(math, _From, _State) -> erlang:error(badarith).
handle_cast(_, State) -> {noreply, State}.
ERL
# These strings are ordinary module attributes, not include requests.
cat >project/extra/tagged.erl <<'ERL'
-module(tagged).
-import_lib("kernel/import/logger.hrl").
-vsn(42).
-define(REV, {1,-2,$a}).
-vsn(?REV).
-import_lib("missing/" "no-header.hrl").
-export([id/1, guard/1, guard/2, truth/2, strict/0, both/1, short/2, skip/0]).
-dialyzer({nowarn_function, id/1}).
-doc("Returns its argument.").
-doc(#{since => "1.4.0"}).
id(X) -> X.
guard(F) when is_function(F,2) -> yes;
guard(_) -> no.
guard(A,B) -> {A,B}.
truth(A, B) -> {A and B, A or B, A xor B}.
short(guarded, A) when is_integer(A) andalso A > 0 -> positive;
short(guarded, _) -> other;
short(left, A) ->
    try A andalso value catch error:Reason -> Reason end;
short(right, A) ->
    try A orelse value catch error:Reason -> Reason end.
skip() -> {false andalso erlang:error(unreachable), true orelse erlang:error(unreachable)}.
both(X) when X and true -> yes;
both(_) -> no.
strict() ->
    badarg = invalid_not(data),
    A = mark(left, false) and mark(right, true),
    B = mark(third, true) or mark(last, false),
    {A, B, invalid(false, data), invalid(data, true), priority(), collect(5)}.
mark(Key, Value) ->
    self() ! Key,
    Value.
invalid(A, B) ->
    try A and B catch error:badarg -> badarg end.
invalid_not(A) ->
    try not A catch error:badarg -> badarg end.
priority() ->
    try mark(invalid, data) xor erlang:error(second)
    catch error:Reason -> Reason
    end.
collect(0) -> [];
collect(N) ->
    receive Key -> [Key | collect(N-1)]
    after 0 -> [missing]
    end.
ERL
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
-module(bindings). -import_lib("absent.hrl").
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
  def crash(_event, _measurements, _meta, _config), do: :erlang.error(:telemetry_failure)

  def log(%{level: :error, msg: {:report, report}, meta: meta}, %{config: owner}) do
    send(owner, {:report, report.handler_id, report.kind, report.reason,
      meta.domain === [:telemetry], meta.report_cb === &:telemetry.report_cb/1})
    :ok
  end

  defp observe_failure(event, config, token) do
    :ok = :logger.add_handler(:event_probe, Folding, %{config: self()})
    :ok = :telemetry.attach(:monitor, [:telemetry, :handler, :failure],
      &:telemetry_test.handle_event/4, config)
    :ok = :telemetry.attach(:broken, event, &Folding.crash/4, config)
    :ok = :telemetry.execute(event, %{value: 60}, %{})
    receive do
      {[:telemetry, :handler, :failure], ^token, times, meta} ->
        IO.inspect({:failure, meta.kind, meta.reason, meta.handler_id, meta.event_name === event})
        IO.inspect({:measured, is_integer(times.system_time), is_integer(times.monotonic_time)})
    after
      0 -> IO.puts("missing failure")
    end
    receive do
      {:report, id, kind, reason, domain, callback} ->
        IO.inspect({:report_received, id, kind, reason, domain, callback})
    after
      0 -> IO.puts("missing report")
    end
    IO.inspect({:auto_detach, :telemetry.detach(:broken)})
    :ok = :telemetry.detach(:monitor)
    :ok = :logger.remove_handler(:event_probe)
  end

  defp callback_type(external) do
    selected = if external, do: &:tagged.id/1, else: fn arg -> arg end
    case :erlang.fun_info(selected, :type) do
      {:type, :external} -> :remote
      {:type, :local} -> :local
      _ -> :unexpected
    end
  end

  defp observed_capture do
    IO.puts("evaluated capture")
    &:tagged.id/1
  end

  defp observed_type do
    case :erlang.fun_info(observed_capture(), :type) do
      {:type, :local} -> :unexpected
      {:type, :external} -> :remote
      _ -> :unexpected
    end
  end

  defp provider do
    :persistent_term.put(:provider, {:tagged, :tagged})
    {module, data} = :persistent_term.get(:provider)
    {module.id(42), data === :tagged}
  end

  def ambiguous do
    provider()
    :persistent_term.put(:provider, {:bindings, :tagged})
  end

  def ambiguous_capture do
    owner = if System.get_env("EXN_OWNER") == "first", do: :tagged, else: :bindings
    &owner.id/1
  end

  defp capture_owner do
    IO.puts("evaluated owner")
    :tagged
  end

  defp capture_from(owner, data) do
    f = &owner.id/1
    {f.(42), f === &:tagged.id/1, f === &:tagged.guard/1, :erlang.fun_info(f, :module), data}
  end

  defp capture_arg do
    IO.puts("evaluated argument")
    17
  end

  defp dynamic_captures do
    IO.inspect({:direct, capture_owner().id(capture_arg())})
    f = &capture_owner().id/1
    IO.inspect({:computed, f.(1), f.(2), :erlang.fun_info(f, :type)})
    IO.inspect({:variable, capture_from(:tagged, :tagged)})
  end

  def main do
    dynamic_captures()
    IO.inspect({:short, :tagged.short(:left, true), :tagged.short(:right, false), :tagged.skip()})
    IO.inspect({:bad_left, :tagged.short(:left, 1), :tagged.short(:right, :data)})
    IO.inspect({:guarded, :tagged.short(:guarded, 1), :tagged.short(:guarded, :atom)})
    IO.inspect({:truth, :tagged.truth(false, false), :tagged.truth(false, true)})
    IO.inspect({:truth, :tagged.truth(true, false), :tagged.truth(true, true)})
    IO.inspect({:strict_guard, :tagged.both(true), :tagged.both(false), :tagged.both(1)})
    IO.inspect({:callback_type, callback_type(true), callback_type(false), observed_type()})
    IO.inspect({:provider, provider()})
    [{:vsn, [telemetry_vsn]} | telemetry_attrs] = :telemetry.module_info(:attributes)
    IO.inspect({:telemetry_attributes, is_integer(telemetry_vsn),
      telemetry_attrs === [import_lib: ~c"kernel/import/logger.hrl"]})
    {message, arguments} = :telemetry.report_cb(%{event_name: [:a]})
    IO.inspect({:report, message === ~c"Using execute/3 with a single event value is deprecated. Use a measurement map instead.", arguments})
    IO.inspect({:guard, :tagged.guard(&:tagged.id/1), :tagged.guard(&:tagged.guard/2), :tagged.guard(:atom)})
    IO.inspect({:attributes, :tagged.module_info(:attributes) === [import_lib: ~c"kernel/import/logger.hrl", vsn: [42], vsn: [{1, -2, 97}], import_lib: ~c"missing/no-header.hrl", dialyzer: [nowarn_function: {:id, 1}]]})
    IO.inspect({:reflection, apply(:tagged, :module_info, [:attributes]) === :tagged.module_info(:attributes)})
    [{:vsn, [version]} | attrs] = :bindings.module_info(:attributes)
    IO.inspect({:implicit, is_integer(version), attrs === [import_lib: ~c"absent.hrl"]})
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
    {a, b, first_error, second_error, reason, order} = :tagged.strict()
    IO.inspect({:strict, a, b, first_error, second_error, reason})
    IO.inspect({:evaluation, order})
    {:ok, server} = :telemetry_handler_table.start_link()
    {:telemetry_ets, _lookup, tid} = :persistent_term.get(:telemetry)
    IO.inspect({:registered, Process.whereis(:telemetry_handler_table) === server,
      :ets.info(tid, :owner) === server})
    IO.inspect({:handler_table, :ets.info(tid, :keypos),
      :telemetry_handler_table.list_for_event([:alpha, :beta]) === []})
    event = [:alpha, :beta]
    callback = &:telemetry_test.handle_event/4
    token = make_ref()
    config = %{dest_pid: self(), ref: token}
    :ok = :telemetry_handler_table.insert(:observer, [event], callback, config)
    [{:handler, :observer, ^event, fun, state}] = :telemetry_handler_table.list_for_event(event)
    IO.inspect({:retrieved, fun === callback, state === config})
    payload = {event, token, %{value: 33}, %{tag: :ready}}
    result = fun.(event, %{value: 33}, %{tag: :ready}, state)
    seen = receive do
      received -> received === payload
    after
      0 -> false
    end
    IO.inspect({:invoked, result === payload, seen})
    :ok = :telemetry_handler_table.delete(:observer)
    IO.inspect({:removed, :telemetry_handler_table.list_for_event(event) === []})
    :ok = :telemetry.attach(:public, event, callback, config)
    IO.inspect({:attached, :telemetry_handler_table.list_for_event(event) ===
      [{:handler, :public, event, callback, config}]})
    IO.inspect({:duplicate, :telemetry.attach(:public, event, callback, config)})
    :ok = :telemetry.execute(event, %{value: 58}, %{tag: :dispatched})
    dispatch = receive do
      message -> message === {event, token, %{value: 58}, %{tag: :dispatched}}
    after
      0 -> false
    end
    IO.inspect({:executed, dispatch})
    :ok = :telemetry.detach(:public)
    :ok = :telemetry.execute(event, %{value: 59}, %{tag: :silent})
    silent = receive do
      _ -> false
    after
      0 -> true
    end
    IO.inspect({:silent, silent})
    observe_failure(event, config, token)
    IO.inspect({:detached, :telemetry_handler_table.list_for_event(event) === [],
      :telemetry.detach(:public)})
    captures = :ets.new(:captures, [:ordered_set])
    one = &:tagged.guard/1
    owner = :tagged
    dynamic = &owner.guard/1
    two = &:tagged.guard/2
    other = &:tagged.id/1
    true = :ets.insert(captures, [{other, :other}, {two, :two}, {one, :one}, {:atom, :data}])
    IO.inspect({:saved_owner, dynamic === one, :ets.lookup(captures, dynamic) === [{one, :one}]})
    IO.inspect({:ordered_captures, :ets.match_object(captures, :_) ===
      [{:atom, :data}, {one, :one}, {two, :two}, {other, :other}]})
    IO.inspect({:capture_pattern, :ets.match_object(captures, {two, :_}) === [{two, :two}],
      :ets.select_count(captures, [{{:"$1", :_}, [{:"=:=", :"$1", {:const, one}}], [true]}])})
    IO.inspect({:invalid_arities,
      :ets.select_count(captures, [{{:"$1", :_}, [{:is_function, :"$1", -1}], [true]}]),
      :ets.select_count(captures, [{{:"$1", :_}, [{:is_function, :"$1", :bad}], [true]}])})
    left = &:telemetry_ets.list_for_event/2
    right = &:telemetry_pt.list_for_event/2
    mixed = :ets.new(:mixed, [:ordered_set])
    true = :ets.insert(mixed, [{self(), :pid}, {right, :pt}, {token, :ref}, {left, :ets}])
    IO.inspect({:capture_order, :ets.match_object(mixed, :_) ===
      [{token, :ref}, {left, :ets}, {right, :pt}, {self(), :pid}]})
    IO.inspect({:arity_counts,
      :ets.select_count(captures, [{{:"$1", :_}, [{:is_function, :"$1"}], [true]}]),
      :ets.select_count(captures, [{{:"$1", :_}, [{:is_function, :"$1", 1}], [true]}])})
    true = :ets.delete_object(captures, {one, :one})
    IO.inspect({:distinct, :ets.member(captures, one), :ets.member(captures, two)})
    :ok = :gen_server.stop(server)
    IO.inspect({:released, Process.whereis(:telemetry_handler_table),
      :ets.info(tid, :size), :persistent_term.get(:telemetry, :erased) === :erased})
    {:ok, supervisor} = :telemetry_sup.start_link()
    {:telemetry_ets, _, table} = :persistent_term.get(:telemetry)
    child = Process.whereis(:telemetry_handler_table)
    IO.inspect({:supervised, Process.whereis(:telemetry_sup) === supervisor,
      is_pid(child), :ets.info(table, :owner) === child})
    :ok = Supervisor.stop(supervisor)
    IO.inspect({:stopped, Process.whereis(:telemetry_sup),
      Process.whereis(:telemetry_handler_table), :ets.info(table, :size)})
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
    keyed = :ets.new(:by_event, [:duplicate_bag, :protected, {:keypos, 3}, {:read_concurrency, true}])
    true = :ets.insert(keyed, row)
    IO.inspect({:event_key, :telemetry_ets.list_for_event(keyed, [:alpha, :beta]) === [row]})
    true = :ets.delete_object(keyed, row)
    {:ok, ^keyed} = :telemetry_ets.insert(keyed, :id, [[:alpha, :beta], [:other]], :f, :config)
    IO.inspect({:two_keys, :telemetry_ets.list_for_event(keyed, [:alpha, :beta]) === [row],
      :telemetry_ets.list_for_event(keyed, [:other]) === [{:handler, :id, [:other], :f, :config}]})
    IO.inspect({:duplicate_id, :telemetry_ets.insert(keyed, :id, [[:alpha]], :f, :config)})
    {:ok, ^keyed} = :telemetry_ets.delete(keyed, :id)
    IO.inspect({:removed_id, :ets.info(keyed, :size), :telemetry_ets.delete(keyed, :id)})
    true = :ets.delete(keyed)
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
          has("telemetry.report_cb/1") and has("tagged.guard/1") and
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
  test "$(grep -c -Fx "evaluated owner" "$out/$target")" = 3
  grep -Fx "{:direct, 17}" "$out/$target"
  grep -Fx "{:computed, 1, 2, {:type, :local}}" "$out/$target"
  grep -Fx "{:variable, {42, true, false, {:module, :tagged}, :tagged}}" "$out/$target"
  test "$(grep -c -Fx "evaluated capture" "$out/$target")" = 1
  grep -Fx "{:callback_type, :remote, :local, :remote}" "$out/$target"
  grep -Fx "{:short, :value, :value, {false, true}}" "$out/$target"
  grep -Fx "{:bad_left, {:badarg, 1}, {:badarg, :data}}" "$out/$target"
  grep -Fx "{:guarded, :positive, :other}" "$out/$target"
  grep -Fx "{:strict_guard, :yes, :no, :no}" "$out/$target"
  grep -Fx "{:truth, {false, false, false}, {false, true, true}}" "$out/$target"
  grep -Fx "{:truth, {false, true, true}, {true, true, false}}" "$out/$target"
  grep -Fx "{:provider, {42, true}}" "$out/$target"
  grep -Fx "{:attributes, true}" "$out/$target"
  grep -Fx "{:telemetry_attributes, true, true}" "$out/$target"
  grep -Fx "{:report, true, []}" "$out/$target"
  grep -Fx "{:guard, :no, :yes, :no}" "$out/$target"
  grep -Fx "{:reflection, true}" "$out/$target"
  grep -Fx "{:implicit, true, true}" "$out/$target"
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
  (cd project && mix run --no-start --no-compile -e ':ok = :logger.remove_handler(:default); Folding.messages()') >"$out/messages"
else
  exn emit-rust project --entry Folding.messages/0 --actor --out-dir messages
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == [] and
    (.functions | has("telemetry_ets.list_by_prefix/2") and
      has("telemetry_sup.start_link/0") and has("telemetry_sup.init/1") and
      has("telemetry_ets.list_for_event/2") and has("telemetry_handler_table.start_link/0") and
      has("telemetry_handler_table.list_for_event/1") and has("telemetry_ets.insert/5") and
      has("telemetry_ets.delete/2") and
      has("telemetry_handler_table.insert/4") and has("telemetry_handler_table.delete/1") and
      has("telemetry.attach/4") and has("telemetry.attach_many/4") and has("telemetry.detach/1") and
      has("telemetry.execute/3") and has("telemetry.do_execute/4") and
      has("logger.macro_log/4") and
      has("telemetry_handler_table.handle_call/3") and
      has("telemetry_handler_table.init/1") and has("telemetry_handler_table.terminate/2") and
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
grep -Fx "{:registered, true, true}" "$out/messages"
grep -Fx "{:released, nil, :undefined, true}" "$out/messages"
grep -Fx "{:supervised, true, true, true}" "$out/messages"
grep -Fx "{:stopped, nil, nil, :undefined}" "$out/messages"
grep -Fx "{:event_key, true}" "$out/messages"
grep -Fx "{:handler_table, 3, true}" "$out/messages"
grep -Fx "{:retrieved, true, true}" "$out/messages"
grep -Fx "{:invoked, true, true}" "$out/messages"
grep -Fx "{:removed, true}" "$out/messages"
grep -Fx "{:strict, false, true, :badarg, :badarg, :second}" "$out/messages"
grep -Fx "{:evaluation, [:left, :right, :third, :last, :invalid]}" "$out/messages"
grep -Fx "{:attached, true}" "$out/messages"
grep -Fx "{:executed, true}" "$out/messages"
grep -Fx "{:silent, true}" "$out/messages"
grep -Fx "{:failure, :error, :telemetry_failure, :broken, true}" "$out/messages"
grep -Fx "{:measured, true, true}" "$out/messages"
grep -Fx "{:report_received, :broken, :error, :telemetry_failure, true, true}" "$out/messages"
grep -Fx "{:auto_detach, {:error, :not_found}}" "$out/messages"
grep -Fx "{:duplicate, {:error, :already_exists}}" "$out/messages"
grep -Fx "{:detached, true, {:error, :not_found}}" "$out/messages"
grep -Fx "{:saved_owner, true, true}" "$out/messages"
grep -Fx "{:ordered_captures, true}" "$out/messages"
grep -Fx "{:arity_counts, 3, 2}" "$out/messages"
grep -Fx "{:distinct, false, true}" "$out/messages"
grep -Fx "{:capture_pattern, true, 1}" "$out/messages"
grep -Fx "{:invalid_arities, 0, 0}" "$out/messages"
grep -Fx "{:capture_order, true}" "$out/messages"
grep -Fx "{:two_keys, true, true}" "$out/messages"
grep -Fx "{:duplicate_id, {:error, :already_exists}}" "$out/messages"
grep -Fx "{:removed_id, 0, {:error, :not_found}}" "$out/messages"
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

# Module overrides admit or suppress each report. Only the primary
# debug level exposes state. Monitor every exit, including silent ones.
cat >levels.ex <<'EX'
defmodule LevelGate do
  use GenServer
  @impl GenServer
  def init(value), do: {:ok, value}
  @impl GenServer
  def handle_cast({:fail, value}, state), do: {:stop, {:failed, value}, state}
  def run do
    fail(:initial)
    :ok = :logger.set_primary_config(:level, :none)
    fail(:quiet)
    :ok = :logger.set_module_level(:gen_server, :error)
    fail(:module)
    :ok = :logger.unset_module_level(:gen_server)
    :ok = :logger.set_primary_config(:level, :error)
    fail(:primary)
    :ok = :logger.set_module_level(:gen_server, :critical)
    fail(:suppressed)
    :ok = :logger.unset_module_level(:gen_server)
    :ok = :logger.set_primary_config(:level, :critical)
    fail(:critical)
    :ok = :logger.set_primary_config(:level, :debug)
    fail(:visible)
    :ok = :logger.set_primary_config(%{})
    IO.inspect(:logger.get_primary_config().level)
    IO.puts("complete")
  end
  defp fail(value) do
    {:ok, pid} = GenServer.start(__MODULE__, value, name: :level_gate)
    ref = Process.monitor(pid)
    :ok = GenServer.cast(pid, {:fail, value})
    receive do
      {:DOWN, ^ref, :process, ^pid, {:failed, ^value}} -> IO.inspect(value)
    end
  end
end
EX
if [[ $2 == oracle ]]; then
  # The sandbox has a C locale. Give OTP UTF-8 filenames explicitly so
  # VM startup diagnostics never become part of the application report.
  ERL_FLAGS="${ERL_FLAGS:-} +fnu" elixir -r levels.ex -e '
    {:ok, config} = :logger.get_handler_config(:default)
    :ok = :logger.remove_handler(:default)
    options = put_in(config, [:config, :type], :standard_error)
    formatter = Logger.Formatter.new(format: "$message\n", colors: [enabled: false])
    :ok = :logger.add_handler(:default, :logger_std_h, %{options | formatter: formatter})
    LevelGate.run()
    Logger.flush()
  ' >levels.expected 2>levels.report
  for workers in 1 2 4; do
    cp levels.expected "$out/levels-$workers"
    cp levels.report "$out/levels-$workers.err"
  done
else
  exn emit-rust levels.ex --entry LevelGate.run/0 --actor --out-dir levels
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == [] and (.functions | has("logger.report_policy/2"))' \
    levels/reachability.json >/dev/null
  build_independent_program levels
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" levels/target/debug/exnative-application \
      >"$out/levels-$workers" 2>"$out/levels-$workers.err"
  done
fi
for workers in 1 2 4; do
  diff -u <(printf ':initial\n:quiet\n:module\n:primary\n:suppressed\n:critical\n:visible\n:notice\ncomplete\n') "$out/levels-$workers"
  report="$out/levels-$workers.err"
  test "$(grep -Fxc 'GenServer :level_gate terminating' "$report")" = 4
  test "$(grep -c '^State: ' "$report")" = 2
  grep -Fxq 'State: :initial' "$report"
  grep -Fxq 'State: :visible' "$report"
  for label in initial module primary visible; do
    grep -Fxq "** (stop) {:failed, :$label}" "$report"
  done
done

# A call and a separate monitor must both carry the server error and stack.
# Compare the observed terms as well as every reported message and state.
# Keep the application stdout separate from Logger, including its client
# stacks. Only process identifiers differ in the message lines below.
report_messages() {
  local file=$1
  test "$(grep -c '^Last message' "$file")" = 43
  test "$(grep -c '^State: ' "$file")" = 43
  test "$(grep -Fxc 'Last message: {:"$gen_cast", :finish}' "$file")" = 1
  grep -Fxq 'State: :failure' "$file"
  test "$(grep -Fxc 'Last message: {:"$gen_cast", {:close, {:shutdown, :unexpected, 3}}}' "$file")" = 1
  test "$(grep -Fxc 'State: :closing' "$file")" = 5
  test "$(grep -Fxc '** (stop) {:shutdown, :unexpected, 3}' "$file")" = 1
  test "$(grep -c '^\*\* ' "$file")" = 43
  test "$(grep -c '^\*\* (RuntimeError) ' "$file")" = 13
  test "$(grep -c '^\*\* (MatchError) ' "$file")" = 2
  test "$(grep -c '^\*\* (stop) ' "$file")" = 16
  grep -Fxq '** (stop) bad return value: :wrong' "$file"
  grep -Fxq '** (stop) time out' "$file"
  grep -Fxq '** (stop) bad return value: :bogus' "$file"
  grep -Fxq '** (stop) exited in: GenServer.call(:name, :request)' "$file"
  grep -Fxq '    ** (EXIT) time out' "$file"
  grep -Fxq '** (RuntimeError) attempted to call GenServer :test_server but no handle_call/3 clause was provided' "$file"
  test "$(grep -c '^\*\* (ArgumentError) ' "$file")" = 8
  test "$(grep -c '^\*\* (ArithmeticError) ' "$file")" = 2
  test "$(grep -c '^\*\* (FunctionClauseError) ' "$file")" = 1
  # Compare every server line and all waiting clients through
  # the user's entry point. Mix appends its own evaluator stack.
  awk '
    /GenServer .* terminating$/ {
      if (reporting || waiting) exit 1
      sub(/^.*\[error\] /, "")
      sub(/^GenServer #PID<[0-9]+\.[0-9]+\.[0-9]+>/, "GenServer <local PID>")
      print
      servers++
      client = 0
      next
    }
    /^\*\* / {
      reporting = 1
    }
    reporting {
      if (/^    \(folding 0\.1\.0\) [^ ]+:[0-9]+: /) project++
      if (/^    \(stdlib 7\.3\.0\.3\) [^ ]+:[0-9]+: /) stdlib++
      if (/^Last message \(from /) {
        sub(/\(from #PID<[0-9]+\.[0-9]+\.[0-9]+>\)/, "(from <local PID>)")
        waiting = 1
      }
      print
      if (/^State: /) reporting = 0
      next
    }
    /^Client / {
      if (!waiting) exit 1
      waiting = 0
      sub(/^Client #PID<[0-9]+\.[0-9]+\.[0-9]+>/, "Client <local PID>")
      if ($0 != "Client <local PID> is alive") exit 1
      print
      clients++
      client = 1
      next
    }
    client && /^    \(elixir 1\.20\.5\) elixir\.erl:382: :elixir\.eval_external_handler\/3$/ { client = 0 }
    client {
      if (/^    \(stdlib 7\.3\.0\.3\) gen\.erl:[0-9]+: :gen\.do_call\/4$/) calls++
      if (/^    \(stdlib 7\.3\.0\.3\) gen\.erl:[0-9]+: :gen\.(wait|receive)_response\/[23]$/) responses++
      if (/^    \(folding 0\.1\.0\) /) callers++
      print
    }
    END {
      if (reporting || waiting || servers != 43 || project != 44 || stdlib != 112 ||
          clients != 25 || calls != 21 || responses != 4 || callers != 55) exit 1
    }
  ' "$file"
}
if [[ $2 == oracle ]]; then
  (cd project && mix run --no-start --no-compile -e '
    {:ok, config} = :logger.get_handler_config(:default)
    :ok = :logger.remove_handler(:default)
    :ok = :logger.add_handler(:default, :logger_std_h, put_in(config, [:config, :type], :standard_error))
    ServerCrashes.run()
    Logger.flush()
  ') >failure.expected 2>failure.report
  report_messages failure.report >messages.expected
  for workers in 1 2 4; do
    cp failure.expected "$out/failure-$workers"
    cp messages.expected "$out/messages-$workers"
  done
else
  exn emit-rust project --entry ServerCrashes.run/0 --actor --out-dir failure
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == []' failure/reachability.json >/dev/null
  build_independent_program failure
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" failure/target/debug/exnative-application \
      >"$out/failure-$workers" 2>"report-$workers" || {
        status=$?
        tail -n 24 "$out/failure-$workers" "report-$workers" >&2
        exit "$status"
      }
    grep -Fx 'GenServer :test_server terminating' "report-$workers"
    grep -Fx 'State: :ready' "report-$workers"
    report_messages "report-$workers" >"$out/messages-$workers"
  done

  # ServerCrashes also requests caught stacks. Compile the smaller entry
  # separately so that optimization cannot hide missing callback frames.
  exn emit-rust project --entry TerminateExit.run/0 --actor --out-dir shutdown
  jq -e '.original == {} and .original_macro_expansions == {} and
    .unmeasured_macro_functions == []' shutdown/reachability.json >/dev/null
  build_independent_program shutdown
  for workers in 1 2 4; do
    env -i PATH=/unavailable EXN_WORKER_THREADS="$workers" shutdown/target/debug/exnative-application \
      >shutdown.out 2>shutdown.report
    sed -n '/^{:startup_exit, {:error, :shutdown}}$/,/^{:abnormal, :down, :gone}$/p' "$out/failure-$workers" >shutdown.expected
    test "$(wc -l <shutdown.expected)" = 15
    diff -u shutdown.expected shutdown.out
    awk '
      /^GenServer .* terminating$/ { block = ""; include = 0 }
      / TerminateExit\.(terminate\/2|fail_stop\/0)$/ { include = 1 }
      { block = block $0 ORS }
      /^State: / && include { printf "%s", block; reports++ }
      END { if (reports != 5) exit 1 }
    ' "$out/messages-$workers" >shutdown.messages
    diff -u shutdown.messages shutdown.report
  done
fi

for workers in 1 2 4; do
  # The call and the independent monitor must agree on each BIF,
  # argument vector and raw reason before we compare the whole output.
  for expected in \
    "{:builtin, :badarith, :div, [1, 0]}" \
    "{:builtin, :badarg, :element, [0, {:a, :b}]}" \
    "{:builtin, :badarg, :length, [0]}" \
    "{:builtin, :badarg, :tuple_size, [0]}" \
    "{:builtin, :badarg, :bit_size, [0]}" \
    "{:builtin, :badarg, :byte_size, [0]}" \
    "{:builtin, :badarg, :binary_part, [0, 0, 1]}" \
    "{:builtin, :badarg, :binary_part, [0, {-1, 1}]}" \
    "{:builtin, {:badmap, 0}, :map_size, [0]}"; do
    test "$(grep -Fxc "$expected" "$out/failure-$workers")" = 2
  done
  test "$(grep -Fxc "client depth eight" "$out/failure-$workers")" = 1
  # Both call and monitor pattern-match the original RuntimeError struct.
  test "$(grep -Fxc 'attempted to call GenServer :test_server but no handle_call/3 clause was provided' "$out/failure-$workers")" = 2
  test "$(grep -Fxc "{:call_frames, true}" "$out/failure-$workers")" = 32
  for line in 5 6 7 8; do
    test "$(grep -Fxc "{:source, ~c\"extra/failed_server.erl\", $line, []}" "$out/failure-$workers")" = 2
  done
  test "$(grep -Fxc '{:source, ~c"lib/server_crashes.ex", 34, []}' "$out/failure-$workers")" = 2
  test "$(grep -Fxc '{:source, ~c"lib/server_crashes.ex", 87, []}' "$out/failure-$workers")" = 1
  test "$(grep -Fxc '{:source, ~c"lib/server_crashes.ex", 86, [error_info: %{module: Exception}]}' "$out/failure-$workers")" = 1
  test "$(grep -Fxc "{:cast_frames, true}" "$out/failure-$workers")" = 1
  grep -Fx '{"info failed", :handle_info, true}' "$out/failure-$workers"
  grep -Fx '{"timeout failed", :handle_info, true}' "$out/failure-$workers"
  grep -Fx '{"continue failed", :handle_continue, true}' "$out/failure-$workers"
  grep -Fx '{"bad init", true}' "$out/failure-$workers"
  grep -Fx "{:throw, :stopped}" "$out/failure-$workers"
  grep -Fx "{:throw, :down, :normal}" "$out/failure-$workers"
  grep -Fx "{:tuple, :exit, {:shutdown, :requested}}" "$out/failure-$workers"
  grep -Fx "{:tuple, :down, {:shutdown, :requested}}" "$out/failure-$workers"
  grep -Fx "{:helper, :exit, {:helper_exit, 73}}" "$out/failure-$workers"
  grep -Fx "{:helper, :down, {:helper_exit, 73}}" "$out/failure-$workers"
  grep -Fx "{:plain_exit, {:shutdown, 1}}" "$out/failure-$workers"
  grep -Fx "{:caught_exit, :caught}" "$out/failure-$workers"
  grep -Fx '{:stop, "bad stop", true}' "$out/failure-$workers"
  grep -Fx '{:down, "bad stop", true}' "$out/failure-$workers"
  grep -Fx '{:bare_stop, "bad stop", true}' "$out/failure-$workers"
  grep -Fx 'startup caller retained' "$out/failure-$workers"
  grep -Fx 'depth eight' "$out/failure-$workers"
  grep -Fx '{:caught_depth, 4}' "$out/failure-$workers"
  grep -Fx '{:alias_failure, "async failed"}' "$out/failure-$workers"
  grep -Fx 'plain exit' "$out/failure-$workers"
  grep -Fx 'plain monitor' "$out/failure-$workers"
  grep -Fx "finished normally" "$out/failure-$workers"
  grep -Fx "failed to finish" "$out/failure-$workers"
  grep -Fx '{:closed, :shutdown}' "$out/failure-$workers"
  grep -Fx '{:closed, {:shutdown, :planned}}' "$out/failure-$workers"
  grep -Fx '{:closed, {:shutdown, :unexpected, 3}}' "$out/failure-$workers"
  grep -Fx '{:closed, :timeout}' "$out/failure-$workers"
  grep -Fx '{:closed, :noproc}' "$out/failure-$workers"
  grep -Fx '{:closed, {:bad_return_value, :bogus}}' "$out/failure-$workers"
  grep -Fx '{:closed, {:timeout, {GenServer, :call, [:name, :request]}}}' "$out/failure-$workers"
done

# A stack has to belong to the current handler. A previously caught
# stack has the right Rust layout but describes a different failure.
if [[ $2 == rust ]]; then
  # A later write widens the receiver in the next analysis pass.
  if exn check project --native --entry Folding.ambiguous/0 >stdout 2>stderr; then
    echo "accepted a persistent receiver with two possible modules" >&2
    exit 1
  fi
  grep -F "error[EXN-TYPE-UNRESOLVED]: call to id/1 needs a statically resolved module" stderr

  if exn check project --native --entry Folding.ambiguous_capture/0 >stdout 2>stderr; then
    echo "accepted an unchecked capture with two possible owners" >&2
    exit 1
  fi
  grep -F "error[EXN-TYPE-UNRESOLVED]: native make_fun/3 requires a statically resolved module" stderr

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
