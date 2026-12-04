defmodule NativeStringUtf8Contract do
  def main do
    inputs = ["", "plain", "a\u0300", "😀", <<0>>, <<128>>, <<192, 128>>,
      <<237, 160, 128>>, <<244, 144, 128, 128>>, <<225, 187>>, <<225, 187, 65>>,
      <<240, 144, 128>>, <<240, 144, 128, 65>>, <<241, 144, 255, 65>>, <<255, 255, 0>>]
    for input <- inputs do
      IO.inspect({String.valid?(input), String.valid?(input, :fast_ascii),
        apply(String, :valid_character?, [input]), String.replace_invalid(input),
        String.replace_invalid(input, "[x]"), String.replace_invalid(input, <<255>>),
        String.replace_invalid(input, "")})
    end
    for wrong <- [:invalid, <<1::1>>, [65]] do
      IO.inspect(apply(String, :valid_character?, [wrong]))
      observe(fn -> String.valid?(wrong) end)
      observe(fn -> String.replace_invalid(wrong) end)
    end
    observe(fn -> String.valid?("x", :invalid) end)
    observe(fn -> String.replace_invalid("x", :invalid) end)
  end

  def bare_valid, do: String.valid?("λ")
  def bare_repair, do: String.replace_invalid(<<255>>)
  def bare_character, do: apply(String, :valid_character?, ["λ"])

  defp observe(fun) do
    IO.inspect(fun.())
  rescue
    error in FunctionClauseError -> IO.inspect({error.__struct__, Exception.message(error)})
  end
end
