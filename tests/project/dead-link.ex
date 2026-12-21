defmodule DeadLink do
  def run do
    {pid, ref} = spawn_monitor(fn -> :ok end)
    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} -> :ok
    end
    IO.inspect(bound(pid))
    IO.inspect(caught(pid))
  end

  defp bound(pid) do
    Process.link(pid)
  rescue
    error in ErlangError -> {error.original, error.reason, Exception.message(error)}
  end

  defp caught(pid) do
    Process.link(pid)
  catch
    :error, reason -> reason
  end
end
