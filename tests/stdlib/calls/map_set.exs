defmodule StdlibCalls.MapSet do
  def calls do
    entries = [[], [1], [1.0], [1, 1.0, 2], [:a, :b], ["a", {:a}], [1, "a", false]]
    sets = Enum.map(entries, &MapSet.new/1)
    convert = for values <- entries, args <- [[values], [values, &{&1}]], do: {:new, args}
    inspect = for set <- sets, name <- [:size, :to_list], do: {name, [set]}
    compare = for left <- sets, right <- sets,
      name <- [:equal?, :subset?, :disjoint?, :union, :difference, :intersection, :symmetric_difference],
      do: {name, [left, right]}
    update = for set <- sets, key <- [1, 1.0, :a, {:a}, nil], name <- [:member?, :put, :delete],
      do: {name, [set, key]}
    select = for set <- sets, name <- [:filter, :reject, :split_with],
      do: {name, [set, fn item -> if is_number(item), do: :yes end]}
    [{:new, []} | convert ++ inspect ++ compare ++ update ++ select]
  end
end
