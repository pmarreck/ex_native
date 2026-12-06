defmodule RuntimeUnicodeEncodings do
  def main do
    transcode(<<0xE9>>, :latin1, :unicode)
    transcode("é", :utf8, :latin1)
    transcode("é", :unicode, :utf8)
    transcode(<<0xE9>>, :latin1, :latin1)
    transcode("éĀtail", :utf8, :latin1)
    transcode(<<0xC3>>, :unicode, :latin1)
    transcode([65, 256, 66], :latin1, :unicode)
    transcode([65, 256, 66], :unicode, :latin1)
    transcode([65, 256, 66], :unicode, :unicode)
    transcode("abc", :invalid, :utf8)
    transcode("abc", :utf8, :invalid)
    transcode(observe("input", "abc"), observe("source", :invalid), observe("destination", :invalid))
    to_binary([65, [<<0xE9>>, 66]], :latin1)
    to_binary([65, [<<0xC3>>, <<0xA9>>, 66]], :unicode)
    to_binary(<<0xC3>>, :utf8)
    to_list(<<0xE9>>, :latin1)
    to_list("é", :unicode)
    to_list([65, 256, 66], :latin1)
    to_list(<<0xC3>>, :utf8)
    IO.puts("complete")
  end

  defp observe(label, value) do
    IO.puts(label)
    value
  end

  defp transcode(data, source, destination) do
    IO.inspect(:unicode.characters_to_binary(data, source, destination))
  rescue
    error in ArgumentError -> IO.inspect(Exception.message(error))
  end

  defp to_binary(data, source) do
    IO.inspect(:unicode.characters_to_binary(data, source))
  end

  defp to_list(data, source) do
    IO.inspect(:unicode.characters_to_list(data, source))
  end
end
