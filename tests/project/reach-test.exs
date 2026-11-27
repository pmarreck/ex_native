ExUnit.start()

defmodule ExNative.Frontend.ReachTest do
  use ExUnit.Case, async: false

  alias ExNative.Frontend.Reach

  @source ~S'''
  defmodule ReachFixture.Direct do
    def run(fun), do: helper(fun)
    defp helper(fun), do: fun.(1)
    def unused, do: :unused
  end

  defmodule ReachFixture.Captured do
    def go(value), do: value
    def other, do: :other
  end

  defmodule ReachFixture.Server do
    def start, do: GenServer.start_link(ReachFixture.Callbacks, :ok)
  end

  defmodule ReachFixture.Callbacks do
    def init(argument), do: {:ok, argument}
    def handle_call(_request, _from, state), do: {:reply, :ok, state}
    def compile_time_helper, do: Macro.escape(:helper)
  end

  defmodule ReachFixture.Adapter do
    def dispatch(value), do: value
    def unrelated(value), do: value
  end

  defmodule ReachFixture.Shape do
    defstruct [:value]
    def unused_shape, do: :shape
  end

  defimpl Inspect, for: ReachFixture.Shape do
    def inspect(_shape, _options), do: "shape"
  end

  defprotocol ReachFixture.Proto do
    def describe(value)
  end

  defimpl ReachFixture.Proto, for: Integer do
    def describe(value), do: value
  end

  defmodule ReachFixture.Spawned do
    def loop, do: :ok
    def not_spawned, do: :ok
  end

  defmodule ReachFixture.Defaults do
    def pad(value, width \\ 2), do: {value, width}
    def unused_default(value \\ 1), do: value
  end

  defmodule ReachFixture.Unreached do
    def never, do: ReachFixture.Captured.other()
  end

  defmodule ReachFixture.Entry do
    def main do
      ReachFixture.Direct.run(&ReachFixture.Captured.go/1)
      ReachFixture.Server.start()
      adapter = Application.get_env(:reach_fixture, :adapter, ReachFixture.Adapter)
      adapter.dispatch(1)
      IO.puts(inspect(%ReachFixture.Shape{}))
      ReachFixture.Proto.describe(1)
      spawn(ReachFixture.Spawned, :loop, [])
      field = %{name: "field"}.name
      String.upcase(field)
      ReachFixture.Defaults.pad(:x)
    end
  end
  '''

  setup_all do
    modules =
      for {module, binary} <- Code.compile_string(@source, "reach_fixture.ex"), into: %{} do
        {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} =
          :beam_lib.chunks(binary, [:debug_info])
        definitions = Map.new(info.definitions, fn {key, kind, _meta, clauses} -> {key, {kind, clauses}} end)
        {module, %{file: info.file, definitions: definitions}}
      end

    %{
      state: Reach.walk(modules, [{ReachFixture.Entry, :main, 0}]),
      stopped: Reach.walk(modules, [{ReachFixture.Entry, :main, 0}], MapSet.new([{ReachFixture.Direct, :run, 1}]))
    }
  end

  test "follows default arguments to the full definition", %{state: state} do
    assert MapSet.member?(state.seen, {ReachFixture.Defaults, :pad, 1})
    assert MapSet.member?(state.seen, {ReachFixture.Defaults, :pad, 2})
    refute MapSet.member?(state.seen, {ReachFixture.Defaults, :unused_default, 1})
  end

  test "treats stopped functions as external", %{stopped: state} do
    assert Map.has_key?(state.external, {ReachFixture.Direct, :run, 1})
    refute MapSet.member?(state.seen, {ReachFixture.Direct, :run, 1})
    refute MapSet.member?(state.seen, {ReachFixture.Direct, :helper, 1})
    assert MapSet.member?(state.seen, {ReachFixture.Captured, :go, 1})
  end

  test "follows direct calls, private calls, and captures", %{state: state} do
    for mfa <- [
          {ReachFixture.Entry, :main, 0},
          {ReachFixture.Direct, :run, 1},
          {ReachFixture.Direct, :helper, 1},
          {ReachFixture.Captured, :go, 1},
          {ReachFixture.Server, :start, 0}
        ],
        do: assert(MapSet.member?(state.seen, mfa), inspect(mfa))

    refute MapSet.member?(state.seen, {ReachFixture.Direct, :unused, 0})
    refute MapSet.member?(state.seen, {ReachFixture.Captured, :other, 0})
    refute MapSet.member?(state.seen, {ReachFixture.Unreached, :never, 0})
  end

  test "dispatches only reachable functions of modules used as values", %{state: state} do
    assert MapSet.member?(state.seen, {ReachFixture.Callbacks, :init, 1})
    assert MapSet.member?(state.seen, {ReachFixture.Callbacks, :handle_call, 3})
    refute MapSet.member?(state.seen, {ReachFixture.Callbacks, :compile_time_helper, 0})
    assert MapSet.member?(state.seen, {ReachFixture.Adapter, :dispatch, 1})
    refute MapSet.member?(state.seen, {ReachFixture.Adapter, :unrelated, 1})
    assert MapSet.member?(state.seen, {ReachFixture.Spawned, :loop, 0})
    refute MapSet.member?(state.seen, {ReachFixture.Spawned, :not_spawned, 0})
    refute MapSet.member?(state.seen, {ReachFixture.Shape, :unused_shape, 0})
  end

  test "reaches protocol implementations", %{state: state} do
    assert MapSet.member?(state.seen, {ReachFixture.Proto.Integer, :describe, 1})
    assert MapSet.member?(state.seen, {Inspect.ReachFixture.Shape, :inspect, 2})
  end

  test "records external and dynamic calls but not map field access", %{state: state} do
    for mfa <- [{String, :upcase, 1}, {GenServer, :start_link, 2}, {Application, :get_env, 3}],
        do: assert(Map.has_key?(state.external, mfa), inspect(mfa))

    refute Map.has_key?(state.external, {Macro, :escape, 1})
    assert [%{caller: ReachFixture.Entry, function: {:dispatch, 1}}] =
             Enum.filter(state.dynamic, &(&1.caller == ReachFixture.Entry))
  end
end
