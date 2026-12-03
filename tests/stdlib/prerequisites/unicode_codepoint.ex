defmodule NativeUnicodeCodepointContract do
  def main do
    for input <- [
          "",
          "a",
          "ab",
          <<0>>,
          "éx",
          "ह",
          "🧭next",
          <<0x10FFFF::utf8>>,
          <<255>>,
          <<195>>,
          <<0xED, 0xA0, 0x80>>,
          <<0xF4, 0x90, 0x80, 0x80>>,
          <<?a, 255>>,
          <<"é", 255>>,
          <<255, "é">>
        ] do
      case :unicode_util.cp(input) do
        [] -> IO.inspect(:empty)
        [point | tail] when is_binary(tail) -> IO.inspect({point, tail})
        {:error, remainder} -> IO.inspect({:error, remainder})
      end

      IO.inspect(String.next_codepoint(input))
    end
    :ok
  end

  def bare, do: :unicode_util.cp("é")
end
