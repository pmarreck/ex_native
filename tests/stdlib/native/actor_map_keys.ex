defmodule NativeActorMapKeysContract do
  def main do
    owner = self()
    worker = spawn(fn -> :ok end)
    first = make_ref()
    second = make_ref()
    absent = make_ref()

    references = Map.new([{first, :initial}, {second, :second}, {first, :updated}])
    %{^first => matched} = references
    IO.inspect({map_size(references), matched, contains?(references, second), contains?(references, absent)})
    IO.inspect(Map.get(Map.delete(references, first), first, :removed))

    mixed = Map.put(Map.put(references, owner, :owner), worker, :worker)
    IO.inspect({map_size(mixed), Map.fetch!(mixed, owner), Map.fetch!(mixed, worker), Map.fetch!(mixed, second)})

    nested = Map.put(mixed, {worker, first}, :nested)
    IO.inspect({
      Map.fetch!(nested, {worker, first}),
      Map.get(nested, {worker, second}, :missing),
      Map.get(nested, {owner, first}, :missing),
      contains?(nested, worker)
    })
  end

  defp contains?(map, key) when :erlang.is_map_key(key, map), do: true
  defp contains?(_map, _key), do: false
end
