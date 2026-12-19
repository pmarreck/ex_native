defmodule MixedMonitor do
  def run do
    {pid, ref} = spawn_monitor(fn -> :ok end)
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> :ok
    end
    for kind <- [:pid, :named] do
      subject = if kind == :pid, do: pid, else: {:gone, node()}
      monitor = Process.monitor(subject, alias: :demonitor)
      receive do
        {:DOWN, ^monitor, :process, ^subject, :noproc} -> IO.inspect(kind)
      end
      IO.inspect(:erlang.unalias(monitor))
    end
  end
end
