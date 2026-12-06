defmodule Latin1Chardata do
  def main do
    convert([65, [233, [<<0xC3>>, <<0xA9>>]], "Z"], :unicode, :latin1)
    convert([65, [<<0xE9>>, [233]], "Z"], :latin1, :latin1)
    convert([65, [<<0xE9>>, [233]], "Z"], :latin1, :unicode)
    convert([65, [256, "inner"], "outer"], :unicode, :latin1)
    convert([65, [256, "inner"], "outer"], :latin1, :latin1)
    convert([65, [256, "inner"], "outer"], :unicode, :unicode)
    convert([65, <<0xC4>>, <<0x80, 0x78>>, "tail"], :unicode, :latin1)
    convert([65, <<0xC4>>, <<0x80>>, "tail"], :unicode, :latin1)
    convert([65, <<0xC4>>, 256, "tail"], :unicode, :latin1)
    convert([65, [<<0xE2>>, <<0x82>>]], :unicode, :latin1)
    convert([65, [<<0xFF>>, "inner"], "outer"], :unicode, :latin1)
    convert([65, [<<0xE2>>], [<<0xFF, 0x82>>, :invalid], "tail"], :unicode, :latin1)
    convert([65, ["Ā", :invalid], "tail"], :unicode, :latin1)
    convert([65, [:invalid, "Ā"], "tail"], :unicode, :latin1)
    convert([65, [256, :invalid]], :latin1, :unicode)
    convert([65, [256, :invalid]], :latin1, :latin1)
    convert([65, [-1, "tail"]], :unicode, :latin1)
    convert([65, <<0xC4>> | <<0x80>>], :unicode, :latin1)
    convert([65, <<0xC4>> | <<0x80, 0x78>>], :unicode, :latin1)
    convert([65, 256 | "tail"], :unicode, :latin1)
    convert([65 | "Ātail"], :unicode, :latin1)
    convert([65, [256 | "inner"], "outer"], :latin1, :latin1)
    convert([65, [<<0xC4>> | <<0x80, 0x78>>], "outer"], :unicode, :latin1)
    convert([65, [65 | "Ātail"], "outer"], :unicode, :latin1)
    long = :binary.copy("x", 8191)
    convert([<<long::binary, "Ātail">>, "outer"], :unicode, :latin1)
    convert([65 | <<long::binary, "Ātail">>], :unicode, :latin1)
    IO.puts("complete")
  end

  defp convert(data, source, destination) do
    result = :unicode.characters_to_binary(data, source, destination)

    case result do
      {kind, prefix, remainder} when byte_size(prefix) > 32 ->
        IO.inspect({kind, byte_size(prefix), remainder})
      value -> IO.inspect(value)
    end
  rescue
    error in ArgumentError -> IO.inspect(Exception.message(error))
  end
end
