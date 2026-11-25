defmodule NativePrunedActor do
  def main do
    owner = self()

    worker =
      spawn(fn ->
        receive do
          {:request, message} -> send(owner, {:reply, message})
        end
      end)

    send(worker, {:request, "reached worker"})

    receive do
      {:reply, message} -> IO.puts(message)
    after
      3_000 -> IO.puts("missing reply")
    end
  end
end
