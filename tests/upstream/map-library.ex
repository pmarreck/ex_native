defmodule NativeMapLibrary do
  def main do
    [mode] = System.argv()

    source =
      case mode do
        "present" -> %{key: "value"}
        "nil" -> %{key: nil}
        _ -> %{}
      end

    updated =
      Map.update(
        trace("map", source),
        trace("key", :key),
        trace("default", "missing"),
        trace("callback", fn previous ->
          IO.puts("callback invoked")
          if previous == nil, do: "found nil", else: previous
        end)
      )

    IO.puts(inspect(Map.fetch(updated, :key)))
  end

  defp trace(label, value) do
    IO.puts(label)
    value
  end
end
