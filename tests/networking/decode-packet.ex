# The packets that :erlang.decode_packet/3 finds, but for those of HTTP. It does
# no I/O, so both targets have it.
defmodule NativeDecodePacket do
  def main do
    raw()
    lengths()
    length_limits()
    lines()
    line_limits()
    options()
    refused_options()
    refused_data()
    refused_types()
    typed()
  end

  # Neither of these calls reaches the code for HTTP.
  def line_only, do: IO.inspect(:erlang.decode_packet(:line, "one\ntwo", []))
  def length_only, do: IO.inspect(:erlang.decode_packet(2, <<0, 3, "onetwo">>, []))

  # The compiler has neither of these yet.
  def other_type, do: IO.inspect(:erlang.decode_packet(:asn1, "one", []))
  def any_type, do: for(type <- [:line, :raw], do: IO.inspect(decode_as(type)))
  defp decode_as(type), do: :erlang.decode_packet(type, "one\n", [])

  defp raw do
    IO.puts("raw")

    for data <- ["", "a", "one\ntwo", <<0, 255>>] do
      IO.inspect(:erlang.decode_packet(:raw, data, []))
      IO.inspect(:erlang.decode_packet(0, data, []))
      # Raw data has no limits.
      IO.inspect(:erlang.decode_packet(:raw, data, packet_size: 1, line_length: 1))
    end
  end

  defp lengths do
    IO.puts("lengths")
    packets = ["", "a", "one", String.duplicate("long", 80)]

    for packet <- packets, rest <- ["", "rest"] do
      size = byte_size(packet)
      one = <<size>> <> packet <> rest
      IO.inspect(:erlang.decode_packet(1, one, []))
      two = <<size::16>> <> packet <> rest
      IO.inspect(:erlang.decode_packet(2, two, []))
      four = <<size::32>> <> packet <> rest
      IO.inspect(:erlang.decode_packet(4, four, []))
    end

    IO.puts("parts of packets")
    whole = <<0, 0, 2, 1, "rest">>

    for size <- 0..byte_size(whole) do
      part = binary_part(whole, 0, size)
      IO.inspect({part, one(part, []), two(part, []), four(part, [])})
    end
  end

  defp one(data, options), do: :erlang.decode_packet(1, data, options)
  defp two(data, options), do: :erlang.decode_packet(2, data, options)
  defp four(data, options), do: :erlang.decode_packet(4, data, options)

  # The limit is one of the packet without its length.
  defp length_limits do
    IO.puts("length limits")

    for size <- [0, 1, 2, 3, 4, 100] do
      IO.inspect(one(<<3, "abcd">>, packet_size: size))
      IO.inspect(two(<<3::16, "abcd">>, packet_size: size))
      IO.inspect(four(<<3::32, "abcd">>, packet_size: size))
      # It holds before the packet is there, and lines have another.
      IO.inspect(four(<<3::32>>, packet_size: size))
      IO.inspect(four(<<3::32, "abcd">>, line_length: size))
    end

    # OTP keeps the length of a packet in 31 bits.
    for length <- [0x7FFFFFFB, 0x7FFFFFFC, 0x80000000, 0xFFFFFFFB, 0xFFFFFFFC],
        size <- [0, 0x7FFFFFFF, 0xFFFFFFFE, 0xFFFFFFFF] do
      IO.inspect({length, size, four(<<length::32, "abcd">>, packet_size: size)})
    end
  end

  defp lines do
    IO.puts("lines")

    for data <- ["", "a", "\n", "a\n", "a\r\n", "a\r", "one\ntwo\n", "\n\n", "one\r\ntwo", "é\n"] do
      IO.inspect({data, line(data, [])})
    end

    IO.puts("other ends of lines")

    for end_of_line <- [?;, 0, 255, ?\r] do
      data = <<"one;two", 0, "three", 255, "four\r\nfive">>
      IO.inspect(line(data, line_delimiter: end_of_line))
      IO.inspect(line("none", line_delimiter: end_of_line))
    end
  end

  defp line(data, options), do: :erlang.decode_packet(:line, data, options)

  # A line that is too long is refused, or cut to its first part.
  defp line_limits do
    IO.puts("line limits")

    for data <- ["abc\nrest", "abcd", ""], size <- [0, 1, 3, 4, 5, 9] do
      packet_size = line(data, packet_size: size)
      line_length = line(data, line_length: size)
      both = line(data, packet_size: 3, line_length: size)
      IO.inspect({data, size, packet_size, line_length, both})
    end

    IO.inspect(cut_lines("one line and\nanother\n", []))
  end

  defp cut_lines(data, found) do
    case line(data, line_length: 5) do
      {:ok, line, rest} -> cut_lines(rest, [line | found])
      _ -> Enum.reverse(found)
    end
  end

  # OTP takes the last value of an option.
  defp options do
    IO.puts("options")
    IO.inspect(line("abc\n", packet_size: 1, packet_size: 9))
    IO.inspect(line("abc\n", packet_size: 9, packet_size: 1))
    IO.inspect(line("abc\n", line_length: 2, packet_size: 9, line_length: 3))
    IO.inspect(line("abc\n", line_delimiter: ?a, line_delimiter: ?b))
    IO.inspect(line("abc\n", packet_size: 4_294_967_295))
    IO.inspect(line("abc\n", line_length: 4_294_967_295))

    for options <- [[], [packet_size: 2], [line_length: 2], [line_delimiter: ?b]] do
      IO.inspect({options, line("abc\n", options)})
    end
  end

  defp refused_options do
    IO.puts("refused options")

    numbers =
      [-1, 4_294_967_296, 18_446_744_073_709_551_616, -18_446_744_073_709_551_616]

    for number <- numbers, name <- [:packet_size, :line_length, :line_delimiter] do
      refused(fn -> line("abc\n", [{name, number}]) end)
    end

    refused(fn -> line("abc\n", line_delimiter: 256) end)
    refused(fn -> line("abc\n", packet_size: 1.0) end)
    refused(fn -> line("abc\n", packet_size: nil) end)
    refused(fn -> line("abc\n", packet_size: "1") end)
    refused(fn -> line("abc\n", packet_size: :infinity) end)
    refused(fn -> line("abc\n", line_length: [1]) end)
    refused(fn -> line("abc\n", active: 1) end)
    refused(fn -> line("abc\n", packet_size: 1, active: 1) end)
    refused(fn -> line("abc\n", [:packet_size]) end)
    refused(fn -> line("abc\n", [{:packet_size, 4}, :line]) end)
    refused(fn -> line("abc\n", ["packet_size"]) end)
    refused(fn -> line("abc\n", [{"packet_size", 1}]) end)
    refused(fn -> line("abc\n", [{:packet_size, 1, 2}]) end)
    refused(fn -> line("abc\n", [{:packet_size}]) end)
    refused(fn -> line("abc\n", [{}]) end)
    refused(fn -> line("abc\n", [[]]) end)
    refused(fn -> line("abc\n", [[packet_size: 1]]) end)
    refused(fn -> line("abc\n", ~c"abc") end)
    refused(fn -> line("abc\n", [{:packet_size, 9} | :line_length]) end)
    refused(fn -> line("abc\n", [{:packet_size, 9} | {:line_length, 1}]) end)
    refused(fn -> line("abc\n", [:packet_size | 9]) end)
    refused(fn -> line("abc\n", nil) end)
    refused(fn -> line("abc\n", :packet_size) end)
    refused(fn -> line("abc\n", {:packet_size, 9}) end)
    refused(fn -> line("abc\n", %{packet_size: 9}) end)
    refused(fn -> line("abc\n", "packet_size") end)
    refused(fn -> line("abc\n", 9) end)
    for size <- [-1, 4], do: IO.inspect(caught(size))
    for size <- [-1, 4], do: IO.inspect(thrown(size))
    # Only lines have an end to choose.
    refused(fn -> :erlang.decode_packet(:raw, "abc\n", line_delimiter: ?b) end)
    refused(fn -> :erlang.decode_packet(1, "abc\n", line_delimiter: ?b) end)
    refused(fn -> :erlang.decode_packet(:http_bin, "abc\n", line_delimiter: ?b) end)
    refused(fn -> :erlang.decode_packet(:httph, "abc\n", line_delimiter: ?b) end)
  end

  defp refused(call) do
    IO.inspect(call.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end

  # Handlers that name no exception take that of the call.
  defp caught(size) do
    line("abc\n", packet_size: size)
  rescue
    error -> error
  end

  defp thrown(size) do
    line("abc\n", packet_size: size)
  catch
    kind, reason -> {kind, reason}
  end

  defp refused_data do
    IO.puts("other data")
    refused(fn -> line(:abc, []) end)
    refused(fn -> line(nil, []) end)
    refused(fn -> line(1, []) end)
    refused(fn -> line(1.5, []) end)
    refused(fn -> line(~c"abc\n", []) end)
    refused(fn -> line(["abc\n"], []) end)
    refused(fn -> line({"abc\n"}, []) end)
    refused(fn -> line(%{data: "abc\n"}, []) end)
    refused(fn -> :erlang.decode_packet(:http_bin, :abc, []) end)
    refused(fn -> :erlang.decode_packet(:httph, ~c"abc", []) end)
    refused(fn -> :erlang.decode_packet(4, 4, []) end)
    # OTP says less of the options then.
    refused(fn -> line(:abc, :line_length) end)
    refused(fn -> line(:abc, [:line_length]) end)
    refused(fn -> line(:abc, [:line_length | 1]) end)

    for bits <- [<<1::1>>, <<"abc\n", 1::7>>, <<"abc\n", 1::1, 2::7>>, <<>>] do
      refused(fn -> line(bits, []) end)
      refused(fn -> line(bits, [:line_length]) end)
    end

    # A binary that starts within a byte of another.
    <<_::3, data::binary-size(4), _::5>> = <<1::3, "a\nbc", 0::5>>
    IO.inspect(line(data, []))
  end

  defp refused_types do
    IO.puts("other types")
    refused(fn -> :erlang.decode_packet(3, "abc", []) end)
    refused(fn -> :erlang.decode_packet(-1, "abc", []) end)
    refused(fn -> :erlang.decode_packet(18_446_744_073_709_551_616, "abc", []) end)
    refused(fn -> :erlang.decode_packet(1.0, "abc", []) end)
    refused(fn -> :erlang.decode_packet(:lines, "abc", []) end)
    refused(fn -> :erlang.decode_packet(nil, "abc", packet_size: 1) end)
    refused(fn -> :erlang.decode_packet("line", "abc", []) end)
    refused(fn -> :erlang.decode_packet([], "abc", []) end)
    refused(fn -> :erlang.decode_packet({:line, 1}, "abc", []) end)
    refused(fn -> :erlang.decode_packet(:lines, :abc, []) end)
    refused(fn -> :erlang.decode_packet(:lines, "abc", :none) end)
    refused(fn -> :erlang.decode_packet(:lines, "abc", [1 | 2]) end)
    refused(fn -> :erlang.decode_packet(:lines, :abc, :none) end)
    refused(fn -> :erlang.decode_packet(:lines, :abc, [:none]) end)
  end

  # The packet type decides what a call can find. These accept nothing else.
  defp typed do
    IO.puts("types of packets")
    {:ok, line, rest} = line("one\ntwo", [])
    IO.puts(line <> rest)
    {:ok, packet, rest} = two(<<0, 3, "onetwo">>, [])
    IO.puts(packet <> " " <> rest)
    {:more, length} = two(<<0, 3>>, [])
    IO.inspect(length)
  end
end
