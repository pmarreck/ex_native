defmodule NativeSpawnOptionsContract do
  def main do
    Process.flag(:trap_exit, true)
    parent = self()

    child = Process.spawn(fn -> send(parent, {:plain, self()}) end, [])
    receive do
      {:plain, ^child} -> IO.puts("plain")
    end

    {watched, reference} = Process.spawn(__MODULE__, :announce, [parent], [:monitor, :link])
    receive do
      {:announced, ^watched} -> IO.puts("mfa")
    end
    receive do
      {:DOWN, ^reference, :process, ^watched, :normal} -> IO.puts("down")
    end
    receive do
      {:EXIT, ^watched, :normal} -> IO.puts("linked exit")
    end

    {tagged, tagged_reference} =
      :erlang.spawn_opt(fn -> :ok end, [monitor: [:priority, tag: :custom_down]])
    receive do
      {:custom_down, ^tagged_reference, :process, ^tagged, :normal} -> IO.puts("tagged")
    end

    {stopped, alias_reference} =
      :erlang.spawn_opt(fn -> receive do :stop -> :ok end end, [monitor: [alias: :explicit_unalias]])
    send(alias_reference, {:aliased, stopped})
    receive do
      {:aliased, ^stopped} -> IO.puts("alias")
    end
    send(stopped, :stop)
    receive do
      {:DOWN, ^alias_reference, :process, ^stopped, :normal} -> IO.puts("alias down")
    end
    IO.inspect(Process.unalias(alias_reference))

    for option <- [:monitor, :link] do
      case Process.spawn(fn -> :ok end, [option]) do
        {pid, reference} ->
          receive do
            {:DOWN, ^reference, :process, ^pid, :normal} -> IO.puts("dynamic monitor")
          end

        pid when is_pid(pid) ->
          receive do
            {:EXIT, ^pid, :normal} -> IO.puts("dynamic link")
          end
      end
    end

    IO.inspect(invalid_options([:invalid]))
    IO.inspect(invalid_options([priority: :bad]))
    IO.inspect(invalid_options([:link | :improper]))
    IO.inspect(invalid_options(:invalid))
  end

  def announce(parent), do: send(parent, {:announced, self()})

  defp invalid_options(options) do
    _ = :erlang.spawn_opt(fn -> :ok end, options)
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
