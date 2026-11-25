defmodule NativeGuardCoverage do
  def main do
    [mode, text] = System.argv()
    value = input(mode, text)

    IO.puts(
      case value do
        _ when is_integer(value) -> Integer.to_string(value)
        atom when is_atom(atom) -> Atom.to_string(value)
        str -> String.trim(str)
      end
    )
  end

  def aliases do
    [mode, text] = System.argv()
    value = input(mode, text)

    IO.puts(
      case value do
        alias_value = original when is_integer(alias_value) ->
          IO.puts(Integer.to_string(value))
          Integer.to_string(original)

        name when is_atom(name) ->
          Atom.to_string(name)

        remainder ->
          String.trim(remainder)
      end
    )
  end

  def overlap do
    [mode, word] = System.argv()
    value =
      cond do
        mode == "binary" -> word
        mode == "positive" -> 26
        true -> 25
      end

    IO.puts(
      case value do
        integer when is_integer(integer) and integer > 25 -> "positive"
        integer when is_integer(integer) -> Integer.to_string(integer)
        text -> String.trim(text)
      end
    )
  end

  def negated do
    [mode, word] = System.argv()
    value = if mode == "integer", do: 25, else: word

    IO.puts(
      case value do
        other = subject when not is_integer(subject) ->
          String.trim(other) <> String.trim(value)

        number ->
          Integer.to_string(number)
      end
    )
  end

  defp input("integer", _), do: 25
  defp input("atom", _), do: :selected
  defp input(_, text), do: text
end
