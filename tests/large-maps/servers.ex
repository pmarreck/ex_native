defmodule NativeLargeMaps.Server do
  use GenServer

  def init(kind), do: {:ok, %{kind: kind, entries: %{}, tuples: %{}, seen: 0}}

  def handle_cast({:entry, number}, state) do
    {:noreply, change(state.kind, %{state | seen: state.seen + 1}, number)}
  end

  def handle_call(:result, _from, state) do
    values = Map.values(state.entries) ++ Map.values(state.tuples)
    {:reply, {length(values), state.seen, Enum.sum(values)}, state}
  end

  defp change("add", state, number) do
    %{state | entries: Map.put(state.entries, session(number), number)}
  end

  # Counts for a fixed set of keys.
  defp change("count", state, number) do
    key = session(rem(number * 7919, 1000))
    %{state | entries: Map.update(state.entries, key, 1, &(&1 + 1))}
  end

  # Sessions that begin, and end after 1,000 others.
  defp change("sessions", state, number) do
    entries = Map.put(state.entries, session(number), number)
    %{state | entries: Map.delete(entries, session(number - 1000))}
  end

  # Keys that are not of one simple type are encoded.
  defp change("tuples", state, number) do
    key = if rem(number, 2) == 0, do: {:even, number}, else: {session(number), 1.5}
    %{state | tuples: Map.put(state.tuples, key, number)}
  end

  defp session(number), do: "session-" <> Integer.to_string(number)
end

defmodule NativeLargeMaps do
  def main do
    [kind, count] = System.argv()
    count = String.to_integer(count)
    {:ok, server} = GenServer.start_link(NativeLargeMaps.Server, kind)
    send_all(server, 0, count)
    {size, seen, sum} = GenServer.call(server, :result, 60_000)
    IO.puts("#{kind} #{count} #{size} #{seen} #{sum}")
  end

  # In batches, so that the queue stays short.
  defp send_all(_server, count, count), do: :ok

  defp send_all(server, number, count) do
    GenServer.cast(server, {:entry, number})
    _ = if rem(number, 500) == 499, do: GenServer.call(server, :result, 60_000), else: nil
    send_all(server, number + 1, count)
  end
end
