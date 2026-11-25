defmodule NativeRegexSplit do
  def main do
    [mode, pattern, subject] = System.argv()
    regex = if mode === "unicode", do: Regex.compile!(pattern, "u"), else: Regex.compile!(pattern)
    pieces =
      case mode do
        "parts" -> String.split(subject, regex, parts: 2)
        "trim" -> String.split(subject, regex, trim: true, parts: 3)
        _ -> String.split(subject, regex)
      end

    IO.puts(length(pieces))
    Enum.each(pieces, fn piece -> IO.puts(inspect(piece)) end)
  end
end
