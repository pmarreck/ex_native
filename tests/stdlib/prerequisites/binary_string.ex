defmodule ErlangBinaryStringPrerequisite do
  def beam do
    input = input()
    IO.inspect(String.count(input, "aba"))
    IO.inspect(String.count(input, ["a", "aba", <<255>>]))
    IO.inspect(String.split(input, ","))
    IO.inspect(String.split(input, [",", ",,"], trim: true))
  end

  def native do
    input = input()
    IO.inspect(length(:binary.matches(input, "aba")))
    IO.inspect(length(:binary.matches(input, ["a", "aba", <<255>>])))
    IO.inspect(:binary.split(input, ",", [:global]))
    IO.inspect(:binary.split(input, [",", ",,"], [:global, :trim_all]))
  end

  defp input, do: Enum.at(System.argv(), 0, <<"ababa,aba,,b,", 255, ",">>)
end
