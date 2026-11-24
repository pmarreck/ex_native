defmodule ExNativeBinaryCodec do
  def encode(flags, payload) when flags in 0..63 and byte_size(payload) <= 65_535 do
    length = byte_size(payload)
    checksum = checksum(payload, 0)

    {:ok, <<"EXN", 1::3, flags::6, length::16, payload::binary, checksum::16, 0::7>>}
  end

  def encode(_, _), do: {:error, :outside_packet_limits}

  def decode(<<"EXN", 1::3, flags::6, length::16, payload::binary-size(length), expected::16, 0::7>>) do
    with ^expected <- checksum(payload, 0) do
      {:ok, flags, payload}
    else
      _actual -> {:error, :bad_checksum}
    end
  end

  def decode(<<"EXN", version::3, _::bitstring>>) when version != 1, do: {:error, :bad_version}
  def decode(_), do: {:error, :bad_frame}

  def main do
    case System.argv() do
      ["roundtrip", text | _] -> roundtrip(text)
      ["checksum" | _] -> print_result(decode(<<"EXN", 1::3, 17::6, 1::16, "A", 64::16, 0::7>>))
      ["truncated" | _] -> print_result(decode(<<"EXN", 1::3, 17::6, 10::16, "tiny">>))
      ["version" | _] -> print_result(decode(<<"EXN", 2::3, 17::6, 0::16, 0::16, 0::7>>))
      ["padding" | _] -> print_result(decode(<<"EXN", 1::3, 17::6, 0::16, 0::16, 1::7>>))
      ["flags" | _] ->
        {:error, reason} = encode(64, "")
        IO.puts(reason)
      ["raw" | _] ->
        {:ok, packet} = encode(17, <<0, 255>>)
        {:ok, 17, <<0, 255>>} = decode(packet)
        IO.puts("raw bytes preserved")
      ["vector" | _] ->
        {:ok, packet} = encode(17, "AB")
        IO.puts(packet === <<69, 88, 78, 40, 128, 1, 32, 161, 0, 65, 128>>)
      _ -> roundtrip("hello")
    end
  end

  defp roundtrip(payload) do
    case encode(17, payload) do
      {:ok, packet} when is_binary(packet) ->
        IO.puts(byte_size(packet))
        print_result(decode(packet))

      {:error, reason} ->
        IO.puts(reason)
    end
  end

  defp print_result({:ok, flags, payload}) do
    IO.puts(flags)
    IO.puts(payload)
  end

  defp print_result({:error, reason}), do: IO.puts(reason)

  defp checksum(<<>>, sum), do: sum
  defp checksum(<<byte, rest::binary>>, sum), do: checksum(rest, :erlang.band(sum + byte, 65_535))
end
