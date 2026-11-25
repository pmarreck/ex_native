defmodule NativeActorRegistry do
  def main do
    case System.argv() do
      ["missing"] -> send(:unknown_exnative_process, :ping)
      ["unregister"] -> Process.unregister(:unknown_exnative_process)
      ["reserved"] -> Process.register(self(), nil)
      ["duplicate"] ->
        Process.register(self(), :first)
        Process.register(self(), :second)
      _ ->
        parent = self()
        child = spawn(fn -> worker(parent) end)
        IO.puts(Process.register(child, :exnative_worker))
        IO.puts(Process.whereis(:exnative_worker) === child)
        request = {:ping, parent, "found by name"}
        IO.puts(send(:exnative_worker, request) === request)

        receive do
          {:pong, ^child, text} -> IO.puts(text)
        after
          3_000 -> raise "registered worker did not reply"
        end

        IO.puts(Process.unregister(:exnative_worker))
        IO.puts(is_nil(Process.whereis(:exnative_worker)))
        send(child, :stop)
    end
  end

  defp worker(parent) do
    receive do
      {:ping, ^parent, text} -> send(parent, {:pong, self(), text})
    end

    receive do :stop -> :ok end
  end
end
