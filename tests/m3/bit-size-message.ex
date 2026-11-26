defmodule NativeBitSizeMessage do
  def main do
    [operation, input] = System.argv()
    value = if input == "partial", do: <<5::3>>, else: :not_a_bitstring

    try do
      case operation do
        "bits" -> IO.puts(bit_size(value))
        "bytes" -> IO.puts(:erlang.byte_size(value))
      end
    rescue
      error in ArgumentError -> IO.inspect(Exception.message(error))
    end
  end
end
