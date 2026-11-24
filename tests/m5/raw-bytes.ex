defmodule NativeRawBytes do
  @data <<255, 128, 0>>

  def main do
    case @data do
      <<255, second, 0>> -> IO.puts(second)
      _ -> IO.puts("unexpected bytes")
    end

    IO.puts(@data === <<255, 128, 0>>)
    IO.puts(@data == <<255, 128, 1>>)
    IO.puts(byte_size(@data))
    IO.puts(bit_size(@data))
    IO.puts(byte_size(<<5::3>>))
    IO.puts(bit_size(<<5::3>>))
    IO.puts(<<65, 0, 66>>)
  end

  def invalid_text do
    IO.puts("before")
    IO.puts(<<65, 255, 66>>)
  end
end
