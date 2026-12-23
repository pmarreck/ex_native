defmodule NativeBinaryPieces.Server do
  use GenServer

  def init(kind), do: {:ok, %{buffer: "", kind: kind, seen: 0, sum: 0}}

  def handle_cast({:data, data}, state) do
    state = %{state | buffer: state.buffer <> data, seen: state.seen + 1}
    {:noreply, look(state.kind, state)}
  end

  def handle_call(:result, _from, state) do
    {:reply, {byte_size(state.buffer), state.seen, state.sum}, state}
  end

  # What a protocol does with its buffer after each message.
  defp look("collect", state), do: state

  # The length is in front, and the packet is not complete until the end.
  defp look("header", state) do
    case state.buffer do
      <<length::32, _body::binary-size(length), _rest::binary>> -> %{state | sum: length}
      <<first, _::binary>> -> %{state | sum: state.sum + first}
      _ -> state
    end
  end

  # Takes each complete packet of 4,000 bytes off the front.
  defp look("packets", state) do
    case state.buffer do
      <<number::32, body::binary-size(3996), rest::binary>> ->
        %{state | buffer: rest, sum: rem(state.sum * 31 + number + :binary.last(body), 1_000_003)}

      _ ->
        state
    end
  end

  defp look("tail", state) do
    part = binary_part(state.buffer, byte_size(state.buffer) - 20, 20)
    %{state | sum: rem(state.sum * 31 + :binary.first(part) * 7 + :binary.last(part), 1_000_003)}
  end
end

defmodule NativeBinaryPieces do
  def main do
    [kind, count] = System.argv()
    count = String.to_integer(count)
    {:ok, server} = GenServer.start_link(NativeBinaryPieces.Server, kind)
    send_all(server, 0, count)
    {size, seen, sum} = GenServer.call(server, :result, 60_000)
    IO.puts("#{kind} #{count} #{size} #{seen} #{sum}")
  end

  # In batches, so that the queue stays short.
  defp send_all(_server, count, count), do: :ok

  defp send_all(server, number, count) do
    GenServer.cast(server, {:data, piece(number)})
    _ = if rem(number, 500) == 499, do: GenServer.call(server, :result, 60_000), else: nil
    send_all(server, number + 1, count)
  end

  defp piece(number) do
    text = String.duplicate(<<97 + rem(number, 26)>>, 92)
    <<255, number::24, number * 31::32, text::binary>>
  end
end
