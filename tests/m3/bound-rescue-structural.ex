defmodule NativeBoundRescueStructural do
  def main do
    [mode, word] = System.argv()
    value = input(word)
    IO.puts(protected(mode, value))
  end

  def unproven do
    [text] = System.argv()

    try do
      case String.to_integer(text) do
        0 -> "zero"
      end
    rescue
      exception -> Exception.message(exception)
    end
  end

  defp input("ordinary"), do: {:ok, "returned"}
  defp input("binary"), do: "unexpected"
  defp input(word), do: {:unexpected, 12, word}

  defp protected(mode, value) do
    try do
      case mode do
        "assignment" ->
          {:ok, text} = value
          text

        _ ->
          case value do
            {:ok, text} -> text
          end
      end
    rescue
      exception ->
        IO.puts(inspect(exception))
        print_term(exception)
        Exception.message(exception)
    end
  end

  defp print_term(%CaseClauseError{term: term}), do: IO.puts(inspect(term))
  defp print_term(%MatchError{term: term}), do: IO.puts(inspect(term))
end
