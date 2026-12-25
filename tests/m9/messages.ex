defmodule NativeActorMessages do
  # Process.info(pid, :messages) shows what waits and leaves it there.
  def main do
    own()
    other()
    gone()
    aliases()
    monitors()
    nested()
  end

  defp own do
    IO.inspect(Process.info(self(), :messages))
    send(self(), :keep)
    send(self(), {:email, 42})
    send(self(), {:email, "text"})
    IO.inspect(Process.info(self(), :messages))
    IO.inspect(Process.info(self(), :messages))
    IO.inspect(Process.info(self(), :message_queue_len))

    receive do
      {:email, value} -> IO.inspect(value)
    end

    {:messages, waiting} = Process.info(self(), :messages)
    IO.inspect({length(waiting), Enum.member?(waiting, :keep), waiting})
    IO.inspect(Process.info(self(), [:messages, :message_queue_len, :messages]))
    IO.inspect(receive(do: (:keep -> :kept)))
    IO.inspect(receive(do: ({:email, text} -> text)))
    IO.inspect(:erlang.process_info(self(), :messages))
  end

  defp other do
    parent = self()

    child =
      spawn(fn ->
        send(parent, :started)
        receive(do: (:finish -> send(parent, :finished)))
      end)

    receive(do: (:started -> :ok))
    send(child, :one)
    send(child, {:email, 7})
    IO.inspect(Process.info(child, :messages))
    send(child, :finish)
    receive(do: (:finished -> :ok))
  end

  defp gone do
    {pid, reference} = spawn_monitor(fn -> :ok end)
    receive(do: ({:DOWN, ^reference, :process, ^pid, :normal} -> :ok))
    IO.inspect(Process.info(pid, :messages))
    IO.inspect(Process.info(pid, [:messages]))
    IO.inspect(:erlang.process_info(pid, :messages))
  end

  # A message through an alias counts if the alias is active on arrival.
  defp aliases do
    destination = Process.alias()
    send(destination, :through_alias)
    IO.inspect(Process.info(self(), :messages))
    Process.unalias(destination)
    send(destination, :too_late)
    IO.inspect(Process.info(self(), :messages))
    receive(do: (:through_alias -> :ok))
  end

  defp monitors do
    {pid, reference} = spawn_monitor(fn -> :ok end)
    await_message()
    {:messages, [down]} = Process.info(self(), :messages)
    IO.inspect(down == {:DOWN, reference, :process, pid, :normal})
    Process.demonitor(reference, [:flush])
    IO.inspect(Process.info(self(), :messages))
  end

  defp await_message do
    if Process.info(self(), :message_queue_len) == {:message_queue_len, 0} do
      Process.sleep(1)
      await_message()
    else
      :ok
    end
  end

  # A message can hold the messages that were read before it.
  defp nested do
    send(self(), :first)
    {:messages, seen} = Process.info(self(), :messages)
    send(self(), {:seen, seen})
    IO.inspect(Process.info(self(), :messages))
  end
end
