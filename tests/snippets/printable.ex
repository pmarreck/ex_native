# PrintableBinary from elixir-snippets at 2164e92.
defmodule PrintableBinary do

  def encode(0), do: "∅" # \0 or possibly ␀ but the spacing on that gets weird; see https://en.wikipedia.org/wiki/C0_and_C1_control_codes
  def encode(1), do: "¯" # Start of Heading
  def encode(2), do: "«" # Start of Text
  def encode(3), do: "»" # End of Text
  def encode(4), do: "ϟ" # control-D, or "end of transmission" signal. 3bytes: ⌁, 2bytes: ϟ
  def encode(5), do: "¿" # Enquiry (ENQ)
  def encode(6), do: "¡" # Acknowledge (ACK)
  def encode(7), do: "ª" # \a (bell). 2bytes: ª. 4 bytes: 🔔
  def encode(8), do: "⌫"  # \b (backspace). 3bytes: ⌫
  def encode(9), do: "⇥" # \t (tab). 3 bytes: ⇥
  def encode(10), do: "⇩" # \n (newline or line feed). 3bytes: ⇩
  def encode(11), do: "↧" # \v (vertical tab). 3bytes: ↧
  def encode(12), do: "§" # \f 2bytes: § (could also use ↡ for form feed/page break, but that takes 3 bytes and is less visually distinct)
  def encode(13), do: "⏎" # \r (carriage return). 3bytes: ⏎
  def encode(14), do: "ȯ" # Shift Out
  def encode(15), do: "ʘ" # Shift Back In
  def encode(16), do: "Ɣ" # Data Link Escape
  def encode(17), do: "¹" # (XON) Device Control 1
  def encode(18), do: "²" # Device Control 2
  def encode(19), do: "º" # (XOFF) Device Control 3
  def encode(20), do: "³" # Device Control 4 (used 3 since I wanted 0 for XOFF and using ⁴ is 3 bytes)
  def encode(21), do: "Ͷ" # Negative Acknowledge (NAK)
  def encode(22), do: "ɨ" # Synchronous Idle
  def encode(23), do: "¬" # End of Transmission Block
  def encode(24), do: "©" # Cancel (cancel previous input)
  def encode(25), do: "¦" # End of Medium
  def encode(26), do: "Ƶ️" # control-Z, SIGTSTP/stop/suspend, "soft EOF", possibly consider 🛑 or ⏸? all 4 bytes tho
  def encode(27), do: "⎋" # \e (escape). 3 bytes: ⎋.
  def encode(28), do: "Ξ" # File Separator
  def encode(29), do: "ǁ" # Group Separator
  def encode(30), do: "ǀ" # Record Separator
  def encode(31), do: "¶" # Unit Separator

  # fallthrough to the 3 byte control character symbolic representations (hard to read/indistinct) when no clear 2-byte substitute provided
  # Note: This fallthrough isn't currently reachable because all the values are now accounted for above
  # but you can comment those out if you want this type of representation instead
  def encode(n) when is_integer(n) and n > -1 and n < 32 do
    <<(n + 9216)::utf8>>
  end

  # space. make it visible with a ␣. also prevents unwanted line breaks on actual spaces.
  def encode(32), do: "␣" # \s ?

  # encode double quote to utf8 757 so that it doesn't need to get escaped
  # I wanted something that looked enough like a double quote to be recognizable
  # but different enough to not be mistaken for the normal " character.
  def encode(34), do: "˵"

  # encode backslash to Ʌ so that it doesn't need to get escaped
  def encode(92), do: "Ʌ"

  def encode(n) when is_integer(n) and n > 32 and n < 127 do
    to_string([n])
  end

  # forward delete
  def encode(127), do: "⌦"

  # move encodings of Ø and ø (both 2 bytes) so that ∅ (3 bytes) is visually distinct for NULL
  def encode(152), do: "Ō"
  def encode(184), do: "ŏ"

  def encode(n) when is_integer(n) and n > 127 and n < 192 do
    <<195, n>>
  end

  def encode(n) when is_integer(n) and n > 191 and n < 256 do
    <<196, (n - 192) + 0x80>>
  end

  def encode(n) when is_integer(n) and n > 255 do
    raise "Invalid byte to encode: #{n}"
  end

  def encode(n) when is_list(n) do
    encode(codepoint_list_to_binary(n))
  end

  def encode(<<>>), do: ""
  def encode(<<c::8, rest::binary>>) do
    encode(c) <> encode(rest)
  end

  def to_bytelist(<<>>), do: []
  def to_bytelist(<<c::8, rest::binary>>) do
    [c | to_bytelist(rest)]
  end

  def codepoint_list_to_binary(list) when is_list(list) do
    do_codepoint_list_to_binary("", list)
  end
  defp do_codepoint_list_to_binary(bin, []), do: bin
  defp do_codepoint_list_to_binary(bin, [cp | lst]) when cp > -1 and cp < 256 do
    do_codepoint_list_to_binary(bin <> <<cp>>, lst)
  end


  @decode_charset "∅¯«»ϟ¿¡ª⌫⇥⇩↧§⏎ȯʘƔ¹²º³Ͷɨ¬©¦Ƶ⎋Ξǁǀ¶␣!˵#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[Ʌ]^_`abcdefghijklmnopqrstuvwxyz{|}~⌦ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ŌÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷ŏùúûüýþÿĀāĂăĄąĆćĈĉĊċČčĎďĐđĒēĔĕĖėĘęĚěĜĝĞğĠġĢģĤĥĦħĨĩĪīĬĭĮįİıĲĳĴĵĶķĸĹĺĻļĽľĿ"
                  |> String.codepoints

  def decode(<<>>), do: ""
  # some UTF8 weirdness to hack around... possibly replace offending character, but this works for now
  def decode(<<n::utf8, bin::binary>>) when n == 65039, do: decode(bin)
  def decode(<<n::utf8, bin::binary>>) do
    code = Enum.find_index(@decode_charset, fn cs -> <<n::utf8>> == cs end)
    unless code do
      raise "Character #{inspect(<<n::utf8>>)} with codepoint #{n} and length #{byte_size(<<n::utf8>>)} was not in the decode list"
    end
    <<code>> <> decode(bin)
  end
  def decode(n) when is_list(n) do
    Enum.map(n, fn c -> decode(c) end)
  end
end

defmodule NativePrintableSnippet do
  def main do
    case System.argv() do
      ["all"] -> all_bytes()
      ["inspect"] -> inspection_examples()
      ["decode", input] -> IO.puts(PrintableBinary.decode(input))
      ["segment", tag, size] -> segment(tag, String.to_integer(size))
    end
  end

  defp all_bytes do
    binary = for byte <- 0..255, into: "", do: <<byte>>
    encoded = PrintableBinary.encode(binary)
    IO.puts(encoded)
    IO.puts(PrintableBinary.decode(encoded) === binary)
  end

  defp segment(tag, size) do
    value = if tag === "integer", do: 257, else: nil
    IO.puts(inspect(<<value::size(size)-unit(8)>>))
  end

  defp inspection_examples do
    IO.puts(inspect(<<>>))
    IO.puts(inspect(<<7, 8, 9, 10, 11, 12, 13, 27, 127, 34, 92, 35, 123>>))
    IO.puts(inspect(<<0, 1, 255>>))
    IO.puts(inspect(<<0x9F::utf8>>))
    IO.puts(inspect(<<0xA0::utf8, 0x061C::utf8, 0x200D::utf8, 0x202F::utf8, 0x2060::utf8, 0xFEFF::utf8>>))
    IO.puts(inspect(<<0xFFFE::utf8>>))
    IO.puts(inspect(:binary.copy(<<1>>, 199)))
    IO.puts(inspect(:binary.copy(<<1>>, 200)))
    IO.puts(inspect(:binary.copy(<<1>>, 201)))
    IO.puts(inspect(:binary.copy("é", 4096)))
    IO.puts(inspect(:binary.copy("é", 4097)))
    IO.puts(inspect(:binary.copy("é", 4096) <> <<255>>))
    IO.puts(inspect(:binary.copy(<<35, 123>>, 2048) <> <<255>> <> :binary.copy("z", 3000)))
  end
end
