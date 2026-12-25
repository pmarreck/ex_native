defmodule NoReturnServer do
  # A server loop whose messages are known only after it is analyzed.
  def main do
    parent = self()
    server = spawn(fn -> serve(parent, 0) end)
    for text <- ["one", "two", "three"], do: send(server, {:add, text})
    send(server, :total)

    receive do
      {:total, total} -> IO.puts(total)
    end

    Process.exit(server, :kill)
    sleeper = spawn(fn -> sleep() end)
    IO.puts(Process.alive?(sleeper))
    Process.exit(sleeper, :kill)
  end

  @spec serve(pid(), integer()) :: no_return()
  defp serve(parent, total) do
    receive do
      {:add, text} ->
        serve(parent, total + byte_size(text))

      :total ->
        send(parent, {:total, total})
        serve(parent, total)
    end
  end

  @spec sleep() :: no_return()
  defp sleep, do: Process.sleep(:infinity)

  def stops do
    server = spawn(fn -> stopping(0) end)
    send(server, {:add, "one"})
    send(server, :stop)
  end

  @spec stopping(integer()) :: no_return()
  defp stopping(total) do
    receive do
      {:add, text} -> stopping(total + byte_size(text))
      :stop -> total
    end
  end

  def wakes, do: IO.puts(waking())

  @spec waking() :: no_return()
  defp waking, do: Process.sleep(10)
end
