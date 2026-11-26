defmodule WindowsSdkApp do
  def main do
    [argument] = System.argv()
    IO.puts(String.length(argument))
    IO.puts(argument)
  end
end
