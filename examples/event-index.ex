defmodule ExNativeEventIndex do
  def main do
    events = System.argv()
    case events do
      [] -> report(["int:1", "int:+1", "real:one", "text:label", "int:oops", "text:"])
      _ -> report(events)
    end
  end

  def index(events) do
    for event <- events, {:ok, key, kind} <- [parse(event)], into: %{} do
      {key, kind}
    end
  end

  defp parse(event) do
    with <<"int:", decimal::binary>> <- event do
      try do
        {:ok, String.to_integer(decimal), :integer}
      rescue
        ArgumentError -> :skip
      end
    else
      "real:one" -> {:ok, 1.0, :float}
      <<"text:", key::binary>> when byte_size(key) > 0 -> {:ok, key, :text}
      _ -> :skip
    end
  end

  defp report(events) do
    indexed = index(events)
    IO.puts(map_size(indexed))
    IO.puts(Map.get(indexed, 1, :missing))
    IO.puts(Map.get(indexed, 1.0, :missing))
    IO.puts(Map.get(indexed, "label", :missing))
  end
end
