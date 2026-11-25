defmodule NativeOptionInspection do
  defstruct [:value]

  def main do
    [word] = System.argv()
    IO.puts(inspect(value(word)))
    display = [limit: 12, printable_limit: :infinity, pretty: true, width: 31, base: :hex]
    IO.puts(inspect(value(word), display))

    term =
      IO.inspect(value(word),
        width: 20,
        limit: :infinity,
        width: :infinity,
        binaries: :as_strings,
        charlists: :as_lists,
        syntax_colors: [atom: [:green, "!"], reset: "reset"],
        custom_options: [sort_maps: false]
      )

    IO.puts(term.value)
  end

  defp value(word) do
    IO.puts("evaluated value")
    %NativeOptionInspection{value: word}
  end
end

defimpl Inspect, for: NativeOptionInspection do
  def inspect(%NativeOptionInspection{value: value}, opts) do
    case {opts.limit, opts.printable_limit, opts.pretty, opts.width, opts.base} do
      {200, 4096, false, 80, :decimal} -> "default document"
      {12, :infinity, true, 31, :hex} -> value
      {:infinity, 4096, false, :infinity, :decimal} -> color_document(opts)
      _ -> "unexpected scalar inspect options"
    end
  end

  defp color_document(opts) do
    case {opts.binaries, opts.charlists, opts.syntax_colors, opts.custom_options} do
      {:as_strings, :as_lists, [atom: [:green, "!"], reset: "reset"], [sort_maps: false]} ->
        "custom document"

      _ ->
        "unexpected inspect modes or keyword options"
    end
  end
end
