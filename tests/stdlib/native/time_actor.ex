# Erlang's time functions in an actor program, compared with BEAM's output
# (flake check stdlibNative). A unit known only at run time can be invalid,
# so a spawned process that converts with one must exit with badarg, which
# its monitor receives, as on BEAM. Before the analysis registered that
# failure, the process printed a top-level error and its monitor waited
# forever.
defmodule NativeStdlibTimeActor do
  def convert(time, from, to), do: :erlang.convert_time_unit(time, from, to)
  def stamp(unit), do: :erlang.system_time(unit)

  def main do
    report(fn -> convert(1500, :millisecond, :second) end)
    report(fn -> convert(1500, :millisecond, :fortnight) end)
    report(fn -> convert(1500, 0, :second) end)
    report(fn -> stamp(:bogus) end)
    report(fn -> stamp(:second) > 1_700_000_000 end)
  end

  defp report(fun) do
    parent = self()
    {pid, ref} = spawn_monitor(fn -> send(parent, {:value, fun.()}) end)

    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} ->
        receive do
          {:value, value} -> IO.inspect(value)
        end

      {:DOWN, ^ref, :process, ^pid, {reason, _stack}} ->
        IO.inspect({:died, reason})
    end
  end
end
