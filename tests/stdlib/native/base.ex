defmodule NativeBaseContract do
  def main do
    # Include every byte value, partial groups, complete groups and alignment.
    all_bytes = for byte <- Range.new(0, 255, 1), into: <<>>, do: <<byte>>
    <<_::1, unaligned::binary-size(7), _::7>> = <<0::1, "foobars", 0::7>>
    for data <- [<<>>, <<0>>, "fo", "foo", unaligned, all_bytes] do
      base16(data)
      base32(data)
      hex32(data)
      base64(data)
      url64(data)
    end

    for data <- ["0", "BBGG", <<255, 0>>, "!A======", "AA=====!", "AAAAAAAAA",
                 "!AAAA", "AA==AA==", "!AAA!AAA!", "SGVs\nbG8=", "__8=", "AB=="] do
      malformed(data)
    end
    :ok
  end

  defp base16(data) do
    encoded = Base.encode16(data, case: :lower)
    IO.inspect({encoded, Base.decode16(encoded, case: :mixed), Base.decode16!(encoded, case: :lower),
      Base.valid16?(encoded, case: :mixed)})
    encoded = Base.encode16(data)
    IO.inspect({encoded, Base.decode16(encoded), Base.decode16!(encoded), Base.valid16?(encoded)})
  end

  defp base32(data) do
    encoded = Base.encode32(data, case: :lower, padding: false)
    options = [case: :mixed, padding: false]
    IO.inspect({encoded, Base.decode32(encoded, options), Base.decode32!(encoded, options),
      Base.valid32?(encoded, options)})
    encoded = Base.encode32(data)
    IO.inspect({encoded, Base.decode32(encoded), Base.decode32!(encoded), Base.valid32?(encoded)})
  end

  defp hex32(data) do
    encoded = Base.hex_encode32(data, case: :lower, padding: false)
    options = [case: :lower, padding: false]
    IO.inspect({encoded, Base.hex_decode32(encoded, options), Base.hex_decode32!(encoded, options),
      Base.hex_valid32?(encoded, options)})
    encoded = Base.hex_encode32(data)
    IO.inspect({encoded, Base.hex_decode32(encoded), Base.hex_decode32!(encoded), Base.hex_valid32?(encoded)})
  end

  defp base64(data) do
    encoded = Base.encode64(data, padding: false)
    options = [padding: false, ignore: :whitespace]
    input = <<" ", encoded::binary, "\t\r\n">>
    IO.inspect({encoded, Base.decode64(input, options), Base.decode64!(input, options),
      Base.valid64?(input, options)})
    encoded = Base.encode64(data)
    IO.inspect({encoded, Base.decode64(encoded), Base.decode64!(encoded), Base.valid64?(encoded)})
  end

  defp url64(data) do
    encoded = Base.url_encode64(data, padding: false)
    options = [padding: false, ignore: :whitespace]
    input = <<" ", encoded::binary, "\t\r\n">>
    IO.inspect({encoded, Base.url_decode64(input, options), Base.url_decode64!(input, options),
      Base.url_valid64?(input, options)})
    encoded = Base.url_encode64(data)
    IO.inspect({encoded, Base.url_decode64(encoded), Base.url_decode64!(encoded), Base.url_valid64?(encoded)})
  end

  defp malformed(input) do
    IO.inspect({input, Base.decode16(input), Base.decode32(input), Base.hex_decode32(input),
      Base.decode64(input), Base.url_decode64(input)})
    IO.inspect({Base.valid16?(input), Base.valid32?(input), Base.hex_valid32?(input),
      Base.valid64?(input), Base.url_valid64?(input)})
    show(fn -> Base.decode16!(input) end)
    show(fn -> Base.decode32!(input) end)
    show(fn -> Base.hex_decode32!(input) end)
    show(fn -> Base.decode64!(input) end)
    show(fn -> Base.url_decode64!(input) end)
  end

  defp show(function) do
    IO.inspect({:ok, function.()})
  rescue
    error in ArgumentError -> IO.inspect({:error, Exception.message(error)})
  end
end
