defmodule NativeMatchFrames do
  def main do
    [mode, word] = System.argv()
    {label, value} = select(mode, word)
    IO.puts(label)
    IO.puts(value)
  end

  defp select(mode, word) do
    value =
      case mode do
        "case" -> match_case(word)
        "try" -> match_try(word)
        "assignment" -> match_assignment(word)
        _ -> match_with(word)
      end

    {mode, value}
  end

  defp match_case(word) do
    case word do
      "match" -> "accepted"
    end
  end

  defp match_try(word) do
    try do
      identity(word)
    else
      "match" -> "accepted"
    after
      :ok
    end
  end

  defp match_assignment(word) do
    "match" =
      identity(word)

    "accepted"
  end

  defp match_with(word) do
    with [value] <- String.split(word, ","),
         "match" =
           identity(value) do
      "accepted"
    else
      _ -> "skipped"
    end
  end

  defp identity(word), do: word
end
