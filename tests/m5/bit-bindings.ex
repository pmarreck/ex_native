defmodule NativeBitBindings do
  def main do
    [word] = System.argv()
    byte = 65
    packet = <<(byte = mark("new byte", 66)), mark("old byte", byte)>>
    IO.puts(packet)
    IO.puts(byte)

    width = 1

    packet =
      <<mark("payload", word)::binary-size(
          (width = mark("width", byte_size(word)); width)
        ), mark("suffix", "!")::binary>>

    IO.puts(packet)
    IO.puts(width)
  end

  def construction_order do
    [mode] = System.argv()
    width = if mode == "valid", do: 8, else: -1

    try do
      value = <<mark("first", 65)::size(mark("size", width)), later(mode)>>
      IO.puts(inspect(value))
    rescue
      _ in ArgumentError -> IO.puts("invalid size")
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  defp later(mode) do
    IO.puts("second")
    if mode == "raise", do: raise("later operand raised")
    66
  end

  defp mark(label, value) do
    IO.puts(label)
    value
  end
end
