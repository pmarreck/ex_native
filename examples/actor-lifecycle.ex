defmodule ExNativeActorLifecycle do
  def main do
    owner = self()
    worker = spawn(__MODULE__, :server, [owner])

    receive do
      {:ready, ^worker} -> IO.puts("worker ready")
    end

    send(worker, {:request, owner, "hello"})

    receive do
      {:reply, ^worker, text} -> IO.puts(text)
    end

    send(worker, :stop)

    receive do
      {:stopped, ^worker} -> IO.puts("worker stopped")
    end
  end

  def server(owner) do
    send(owner, {:ready, self()})
    serve(owner)
  end

  defp serve(owner) do
    receive do
      {:request, ^owner, text} ->
        send(owner, {:reply, self(), String.duplicate(text, 2)})
        serve(owner)

      :stop ->
        send(owner, {:stopped, self()})
        :ok
    end
  end
end
