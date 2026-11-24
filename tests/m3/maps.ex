defmodule NativePatternRecord do
  defstruct name: "record", version: 1
end

defmodule NativeMapPatterns do
  def main do
    IO.puts(required(%{needed: nil, spare: :value}))
    IO.puts(required(%{needed: :present}))
    IO.puts(required(%{spare: :value}))
    IO.puts(pinned(%{"key" => 42, :extra => 99}, List.first(System.argv(), "key")))
    IO.puts(record(%NativePatternRecord{}))
    IO.puts(tagged_map(%{__struct__: NativePatternRecord, name: :same_tag}))
    IO.puts(tagged_map(%{__struct__: OtherTag, name: :different_tag}))
    IO.puts(any_map(%{}))
    IO.puts(exact_numeric(%{1 => :integer, 1.0 => :float}, 1.0))
    IO.puts(nested(%{payload: %{needed: :nested}}))
  end

  defp required(%{needed: nil}), do: "present nil"
  defp required(%{needed: value}), do: value
  defp required(_), do: "absent"

  defp pinned(map, key) do
    case map do
      %{^key => value} -> value
      _ -> :missing
    end
  end

  defp record(%NativePatternRecord{name: name}), do: name
  defp tagged_map(%NativePatternRecord{name: name}), do: name
  defp tagged_map(_), do: :wrong_module
  defp any_map(%{}), do: :map

  defp exact_numeric(map, key) do
    case map do
      %{^key => value} -> value
      _ -> :missing
    end
  end

  defp nested(%{payload: %{needed: value}}), do: value
end
