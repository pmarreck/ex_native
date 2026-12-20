defmodule NativeGenServerActions.Worker do
  @behaviour GenServer

  def init({observer, mode}) do
    case mode do
      :continue ->
        send(self(), :queued)
        {:ok, observer, {:continue, :ready}}

      :queued ->
        send(self(), :queued)
        {:ok, observer, 0}

      :timeout ->
        {:ok, observer, 0}

      _ ->
        {:error, :unknown_mode}
    end
  end

  def handle_continue(:ready, observer) do
    send(observer, {:event, :continued})
    {:noreply, observer}
  end

  def handle_info(:queued, observer) do
    send(observer, {:event, :queued})
    {:noreply, observer}
  end

  def handle_info(:timeout, observer) do
    send(observer, {:event, :timeout})
    {:noreply, observer}
  end

  def handle_cast(:barrier, observer) do
    send(observer, {:event, :barrier})
    {:noreply, observer}
  end

  def terminate(:normal, observer) do
    send(observer, {:event, :terminated})
  end
end

defmodule NativeGenServerActions do
  alias NativeGenServerActions.Worker

  def main do
    IO.inspect(start(:unknown))
    {:ok, first} = start(:continue)
    IO.inspect(event())
    IO.inspect(event())
    :ok = GenServer.stop(first)
    IO.inspect(event())

    {:ok, second} = start(:queued)
    IO.inspect(event())
    :ok = GenServer.cast(second, :barrier)
    IO.inspect(event())
    :ok = GenServer.stop(second)
    IO.inspect(event())

    {:ok, third} = start(:timeout)
    IO.inspect(event())
    :ok = GenServer.stop(third)
    IO.inspect(event())
  end

  defp start(mode), do: GenServer.start(Worker, {self(), mode})

  defp event do
    receive do {:event, value} -> value end
  end
end
