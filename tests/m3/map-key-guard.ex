defmodule NativeMapKeyGuard do
  def main do
    args = System.argv()
    key = if List.first(args) === "other", do: :missing, else: :known
    value = source(args)

    case value do
      entry when is_map_key(entry, key) -> IO.inspect(for pair <- value, do: pair)
      entry when not :erlang.is_map_key(key, entry) -> IO.inspect(for pair <- entry, do: pair)
      _ -> IO.puts("map key guard failed")
    end

    case value do
      entry when is_binary(entry) or not is_map_key(entry, key) -> IO.puts("first branch")
      _ -> IO.puts("other")
    end

    case value do
      entry when not is_map_key(entry, key) or is_binary(entry) -> IO.puts("first branch")
      _ -> IO.puts("other")
    end
  end

  defp source([mode, text]) when mode === "known" or mode === "other", do: %{known: text}
  defp source(["bytes", text]), do: text
  defp source(_), do: :unsupported
end
