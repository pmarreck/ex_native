defmodule ExNative.Native.LoggerStandardDevice do
  @moduledoc false

  def start(name, device), do: GenServer.start(__MODULE__, device, name: name)
  def sync(server), do: GenServer.call(server, :filesync)
  def write(server, data), do: GenServer.cast(server, {:write, data})

  def stop(server) do
    case Process.alive?(server) do
      true -> GenServer.stop(server)
      false -> :ok
    end
  end

  def init(device), do: {:ok, device}
  def handle_call(:filesync, _from, device), do: {:reply, :ok, device}

  def handle_cast({:write, data}, device) do
    :ok = :io.put_chars(device, data)
    {:noreply, device}
  end
end
