defmodule ExNative.Native.MapSet do
  @moduledoc false

  def new, do: %MapSet{}

  def new(%MapSet{} = set), do: set

  def new(enumerable) do
    result = Enumerable.reduce(enumerable, {:cont, []}, fn value, entries ->
      {:cont, [{value, []} | entries]}
    end)

    case result do
      {:done, entries} -> %MapSet{map: :maps.from_list(entries)}
      {:halted, entries} -> %MapSet{map: :maps.from_list(entries)}
    end
  end

  def to_list(%MapSet{map: map}), do: Map.keys(map)
end
