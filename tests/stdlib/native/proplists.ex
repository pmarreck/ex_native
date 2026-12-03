defmodule ErlangProplistsContract do
  def main do
    properties = [{:a, 1}, {:b, 2}, {:a, 3}]
    IO.inspect(:proplists.property({:a, true}))
    IO.inspect(:proplists.property(1, false))
    IO.inspect(:proplists.unfold([:a, :b]))
    IO.inspect(:proplists.compact([{:a, false}, {:b, true}]))
    IO.inspect(:proplists.lookup(:a, properties))
    IO.inspect(:proplists.lookup_all(:a, properties))
    IO.inspect(:proplists.is_defined(:b, properties))
    IO.inspect(:proplists.get_value(:missing, properties, 17))
    IO.inspect(:proplists.get_value(:a, properties))
    IO.inspect(:proplists.get_bool(:a, [:a, :b]))
    IO.inspect(:proplists.get_all_values(:a, properties))
    IO.inspect(:proplists.append_values(:a, [{:a, [7, 8]}, {:a, 9}]))
    IO.inspect(:proplists.delete(:b, properties))
    IO.inspect(:lists.sort(:proplists.get_keys(properties)))
    IO.inspect(:proplists.split(properties, [:a, :missing, :a]))
    IO.inspect(:proplists.to_map(properties) === %{a: 1, b: 2})
    # from_map/1 inherits the unspecified enumeration order of maps:to_list/1.
    IO.inspect(:lists.sort(:proplists.from_map(%{exnative_order_a: true, exnative_order_b: 2})))
    IO.inspect(:proplists.substitute_aliases([a: :x], properties))
    IO.inspect(:proplists.substitute_negations([a: :x], [:a, :b]))
    IO.inspect(:proplists.expand([a: [:inserted, :b]], [:a, :b, :a]))
    IO.inspect(:proplists.normalize(properties, [aliases: [a: :x]]))
    IO.inspect(:proplists.to_map(properties, [aliases: [a: :x]]) === %{x: 1, b: 2})
    :ok
  end
end
