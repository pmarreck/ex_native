defmodule WindowsSdkApp do
  def main do
    [argument] = System.argv()
    IO.puts(String.length(argument))
    IO.puts(argument)
    IO.puts(Regex.match?(~r/^cafe/u, argument))
    IO.puts(0.125)
  end
end
