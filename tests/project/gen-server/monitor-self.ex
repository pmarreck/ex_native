defmodule MonitorSelf do
  def run do
    Process.register(self(), :own_name)
    plain = Process.monitor(self())
    IO.inspect({is_reference(plain), Process.demonitor(plain, [:info])})
    probe(Process.monitor(self(), alias: :demonitor))
    probe(Process.monitor(self(), alias: :explicit_unalias))
    probe(Process.monitor(self(), alias: :reply_demonitor))
    probe(Process.monitor(:own_name, alias: :demonitor))
    probe(Process.monitor({:own_name, node()}, alias: :demonitor))
    absent = {:absent, node()}
    ref = Process.monitor(absent)
    receive do
      {:DOWN, ^ref, :process, ^absent, :noproc} -> IO.puts("missing")
    end
    try do
      Process.monitor({:other, :unconnected@host})
    catch
      :error, :badarg -> IO.puts("disconnected")
    end
  end

  defp probe(ref) do
    send(ref, :unexpected)
    active = Process.demonitor(ref, [:info])
    IO.inspect({is_reference(ref), active, :erlang.unalias(ref)})
    receive do
      :unexpected -> IO.puts("delivered")
    after
      0 -> IO.puts("absent")
    end
  end
end
