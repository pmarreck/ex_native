defmodule NativeStringByteSliceContract do
  def bare, do: String.byte_slice("héllo", 0, 2)

  def main do
    inputs = ["", "a", "héllo", "🙂a€b", <<128, 191, 65, 128, 191, 255, 128>>,
      <<192, 128, 65, 237, 160, 128, 66, 244, 144, 128, 128>>,
      <<65, 226, 130>>, <<240, 144, 128, 128, 65>>,
      <<65, 128, 102, 128, 128, 128, 66>>]
    for text <- inputs,
        offset <- %Range{first: -11, last: 11, step: 1},
        length <- %Range{first: 0, last: 11, step: 1} do
      IO.inspect(String.byte_slice(text, offset, length), binaries: :as_binaries, width: :infinity)
    end

    for {text, start, count} <- [
        {"bêta", -1267650600228229401496703205376, 3},
        {"bêta", 1267650600228229401496703205376, 3},
        {"bêta", 1, 1267650600228229401496703205376},
        {"bêta", 0, -1}, {"bêta", :offset, 1}, {<<1::1>>, 0, 1}
      ] do
      try do
        IO.inspect(String.byte_slice(text, start, count), binaries: :as_binaries)
      rescue
        error in FunctionClauseError -> IO.inspect(Exception.message(error))
      end
    end
  end
end
