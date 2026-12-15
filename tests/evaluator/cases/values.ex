# Literals, containers and Kernel's arithmetic and comparisons, which
# expand to calls to :erlang, as the values run/0 returns.
defmodule EvalCase.Literals do
  def run do
    {:atom, 1, 2.5, "binary", [1, 2 | [3]], {1, 2, 3}, %{a: 1, b: [2]}, [1 | 2], {}, %{}}
  end
end

defmodule EvalCase.Arithmetic do
  def run do
    x = 7
    y = 2
    [x + y, x - y, x * y, x / y, div(x, y), rem(x, y), rem(-x, y), div(-x, y), -x, abs(-3), 1 + 2.0, max(x, y), min(x, 1.5), trunc(2.7), round(-2.5)]
  end
end

defmodule EvalCase.Comparisons do
  def run do
    [1 == 1.0, 1 === 1.0, 1 != 2, 1 !== 1.0, 1 < :atom, :atom < {}, {} < %{}, %{} < [], [] < "", {1, 2} < {1, 3}, [1, 2] > [1], not true]
  end
end

defmodule EvalCase.Data do
  def run do
    tuple = {:a, :b, :c}
    map = %{one: 1, two: 2}
    list = [1, 2, 3]
    [elem(tuple, 1), put_elem(tuple, 0, :z), tuple_size(tuple), map_size(map), %{map | one: 10}, map.two, hd(list), tl(list), length(list), list ++ [4], list -- [2], is_list(list), is_map(map), is_atom(nil), is_boolean(false), is_number(1.0)]
  end
end
