defmodule MyApp.Handler do
  def run, do: "selected"
end

defmodule MyApp do
  defp mods, do: Application.fetch_env!(:my_app, :mods)
  defp triple, do: Application.fetch_env!(:my_app, :triple)
  defp invoke(mod), do: IO.puts(apply(mod, :run, []))
  defp field, do: String.to_atom(System.get_env("KEY", "label"))
  defp second_of([_, m | _]), do: m
  defp rest_of([_, _ | rest]), do: rest
  defp reduced(xs), do: invoke(hd(rest_of(xs)))
  defp walker([]), do: :ok
  defp walker([m | more]) do
    invoke(m)
    walker(more)
  end

  def good_second do
    [_, mod | _] = Application.fetch_env!(:my_app, :reverse)
    invoke(mod)
  end
  def bad_second, do: invoke(second_of(mods()))
  def last_of_tail, do: invoke(List.last(tl(triple())))
  def middle_of_tail, do: invoke(hd(tl(triple())))
  def hidden_third do
    [_, _, mod] = triple()
    invoke(mod)
  end
  def via_rest, do: reduced(triple())
  def via_second, do: invoke(second_of(triple()))
  def via_walk, do: walker(tl(triple()))
  def via_walk_last, do: walker(tl(tl(triple())))
  def via_walk_missing, do: walker(Application.fetch_env!(:my_app, :late))
  def same, do: invoke(second_of(Application.fetch_env!(:my_app, :same)))
  def walk_same, do: walker(Application.fetch_env!(:my_app, :same))

  def w_past do
    Application.put_env(:my_app, :mods, [field(), MyApp.Handler])
    invoke(List.last(mods()))
  end
  def w_skip_bad do
    Application.put_env(:my_app, :mods, [field(), Missing.Last])
    invoke(second_of(mods()))
  end
  def w_skip_unknown do
    Application.put_env(:my_app, :mods, [MyApp.Handler, field()])
    invoke(second_of(mods()))
  end
  def w_skip_three do
    Application.put_env(:my_app, :mods, [Missing.First, MyApp.Handler, Missing.Last])
    invoke(second_of(mods()))
  end
  def w_late do
    Application.put_env(:my_app, :mods, [Missing.First, Missing.Last, MyApp.Handler])
    reduced(mods())
  end
  defp pairs, do: Application.fetch_env!(:my_app, :pairs)
  defp handlers, do: Keyword.get_values(pairs(), :handler)
  defp get_second(opts, key), do: invoke(hd(tl(Keyword.get_values(opts, key))))
  def kw_second, do: invoke(second_of(handlers()))
  def kw_direct, do: invoke(hd(tl(Keyword.get_values(pairs(), :handler))))
  def kw_helper, do: get_second(pairs(), :handler)
  def kw_walk, do: walker(tl(handlers()))
  def kw_third, do: reduced(handlers())
  def kw_last, do: invoke(List.last(tl(handlers())))
  defp store([]), do: Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
  defp store([_ | tail]), do: store(tail)
  defp store_bad([]), do: Application.put_env(:my_app, :mods, [MyApp.Handler, Missing.Selected])
  defp store_bad([_ | tail]), do: store_bad(tail)
  defp store_unknown([]), do: Application.put_env(:my_app, :mods, [MyApp.Handler, field()])
  defp store_unknown([_ | tail]), do: store_unknown(tail)
  def after_store do
    store([1, 2])
    invoke(second_of(mods()))
  end
  def after_bad do
    store_bad([1, 2])
    invoke(second_of(mods()))
  end
  def after_unknown do
    store_unknown([1, 2])
    invoke(second_of(mods()))
  end
  defp cycle([]), do: :ok
  defp cycle([_ | tail]) do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    invoke(second_of(mods()))
    cycle(tail)
  end
  def each_write, do: cycle([1, 2])
  defp maybe([]), do: :ok
  defp maybe([_ | tail]) do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    maybe(tail)
  end
  def optional_store do
    maybe(if System.get_env("KEY") == "handler", do: [], else: [1, 2])
    invoke(second_of(mods()))
  end
  defp visit([]), do: invoke(second_of(mods()))
  defp visit([_ | tail]) do
    Application.put_env(:my_app, :mods, [Missing.Ignore, Missing.Inside])
    visit(tail)
  end
  def inside do
    Application.put_env(:my_app, :mods, [Missing.Ignore, MyApp.Handler])
    visit([1, 2])
  end
  defp optional([]), do: :ok
  defp optional([_ | tail]) do
    Application.put_env(:my_app, :reverse, [Missing.Skip, MyApp.Handler])
    optional(tail)
  end
  def choose do
    optional(if System.get_env("KEY") == "handler", do: [], else: [1, 2])
    invoke(second_of(Application.fetch_env!(:my_app, :reverse)))
  end
  defp via, do: mods()
  def after_via do
    Application.put_env(:my_app, :mods, [MyApp.Handler, Missing.Selected])
    invoke(second_of(via()))
  end
  defp a([]), do: :ok
  defp a([_ | tail]) do
    invoke(second_of(mods()))
    b(tail)
  end
  defp b(tail) do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    a(tail)
  end
  def mutual, do: a([1, 2, 3])
  def mutual_ok do
    Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
    a([1, 2, 3])
  end
  def except do
    try do
      Application.put_env(:my_app, :mods, [Missing.Skip, Missing.Rescue])
      raise ArgumentError
    rescue
      ArgumentError -> invoke(second_of(mods()))
    end
  end
  def except_ok do
    try do
      Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
      raise ArgumentError
    rescue
      ArgumentError -> invoke(second_of(mods()))
    end
  end
  def early do
    try do
      if System.get_env("KEY") == "handler", do: raise(ArgumentError), else: :ok
      Application.put_env(:my_app, :mods, [Missing.Skip, MyApp.Handler])
      raise ArgumentError
    rescue
      ArgumentError -> invoke(second_of(mods()))
    end
  end
  defp computed_rows do
    key = field()
    Application.put_env(:my_app, :pairs, [{:handler, MyApp.Handler}, {key, MyApp.Handler}])
  end
  def computed_first do
    computed_rows()
    invoke(Keyword.fetch!(pairs(), :handler))
  end
  def computed_last do
    computed_rows()
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def computed_all do
    computed_rows()
    for {:handler, mod} <- pairs(), do: invoke(mod)
  end

  def computed_bound do
    computed_rows()
    rows = pairs()
    invoke(Map.fetch!(Map.new(rows), :handler))
  end

  defp set_handler do
    computed_rows()
    :handler
  end
  def before_map, do: invoke(:maps.get(set_handler(), Map.new(pairs())))
  def after_map, do: invoke(Map.fetch!(Map.new(pairs()), set_handler()))
  def before_find do
    {:ok, mod} = :maps.find(set_handler(), Map.new(pairs()))
    invoke(mod)
  end
  def after_find do
    {:ok, mod} = Map.fetch(Map.new(pairs()), set_handler())
    invoke(mod)
  end

  def mixed do
    key = field()
    Application.put_env(:my_app, :pairs, [{:handler, MyApp.Handler}, {key, Missing.Hidden}, {:label, MyApp.Handler}])
    invoke(Keyword.fetch!(pairs(), :handler))
    invoke(Map.fetch!(Map.new(pairs()), :label))
  end
  def inverted do
    key = field()
    Application.put_env(:my_app, :pairs, [{:handler, MyApp.Handler}, {key, Missing.Exposed}, {:label, MyApp.Handler}])
    invoke(Keyword.fetch!(pairs(), :label))
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def together do
    computed_rows()
    invoke(Keyword.fetch!(pairs(), :handler))
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def reversed do
    key = field()
    Application.put_env(:my_app, :pairs, [{key, MyApp.Handler}, {:handler, MyApp.Handler}])
  end
  def reverse_first do
    reversed()
    invoke(Keyword.fetch!(pairs(), :handler))
  end
  def reverse_last do
    reversed()
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def main do
    kw_second()
    kw_direct()
    kw_helper()
    good_second()
    last_of_tail()
    hidden_third()
    via_rest()
    via_walk_last()
    same()
    walk_same()
    w_past()
    after_store()
    each_write()
    choose()
    mutual_ok()
    except_ok()
  end
  def inline_get do
    computed_rows()
    invoke(Map.get(Map.new(pairs()), :handler, MyApp.Handler))
  end
  def inline_raw do
    computed_rows()
    invoke(:maps.get(:handler, Map.new(pairs()), MyApp.Handler))
  end
  def before_get, do: invoke(:maps.get(set_handler(), Map.new(pairs()), MyApp.Handler))
  def after_get, do: invoke(Map.get(Map.new(pairs()), set_handler(), MyApp.Handler))
  defp fall do
    computed_rows()
    MyApp.Handler
  end
  def after_fall, do: invoke(Map.get(Map.new(pairs()), :handler, fall()))
  def after_kw, do: invoke(Keyword.get(pairs(), :handler, fall()))
  def inline_kw do
    computed_rows()
    invoke(Keyword.get(pairs(), :handler, MyApp.Handler))
  end
  def later_get do
    IO.inspect(Map.get(%{handler: :hit}, :handler, fall()))
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  defp bad_map do
    Application.put_env(:my_app, :pairs, [handler: Missing.Final])
    %{handler: MyApp.Handler}
  end
  defp bad_key do
    bad_map()
    :handler
  end
  defp restored_map do
    computed_rows()
    %{handler: MyApp.Handler}
  end
  defp restored_index do
    computed_rows()
    1
  end
  def strict_operands do
    case System.get_env("OP") do
      "map entries" -> IO.inspect(%{b: bad_map(), a: set_handler()})
      "duplicate" -> IO.inspect(%{a: bad_map(), a: set_handler()})
      "elements" -> IO.inspect([bad_map(), set_handler()])
      "tail" -> IO.inspect([bad_map() | [set_handler()]])
      "index" -> IO.inspect(Enum.take([bad_map()], restored_index()))
      "get" -> IO.inspect(:maps.get(bad_key(), restored_map(), :missing))
      "kernel order" -> IO.inspect(is_map_key(bad_map(), set_handler()))
      "erlang order" -> IO.inspect(:erlang.is_map_key(bad_key(), restored_map()))
      "predicate" -> IO.inspect(Map.has_key?(bad_map(), set_handler()))
      "kernel" -> IO.inspect(is_map_key(%{handler: true}, set_handler()))
      "erlang" -> IO.inspect(:erlang.is_map_key(set_handler(), %{handler: true}))
      "put" -> IO.inspect(Map.put(bad_map(), :handler, fall()))
      "size" -> IO.inspect(map_size(%{handler: fall()}))
      "field" -> IO.inspect(%{handler: fall()}.handler)
      "list" -> IO.inspect(Enum.take([fall()], 1))
      _ -> IO.inspect(Enum.reverse([fall()]))
    end
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def predicate_last do
    IO.inspect(:maps.is_key(set_handler(), bad_map()))
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  defp bad_number do
    bad_map()
    6
  end
  defp restored_float do
    computed_rows()
    2.0
  end
  defp restored_bool do
    computed_rows()
    true
  end
  def scalar_operands do
    case System.get_env("OP") do
      "sum" -> IO.inspect(bad_number() + restored_index())
      "difference" -> IO.inspect(bad_number() - restored_index())
      "division" -> IO.inspect(bad_number() / restored_index())
      "compare" -> IO.inspect(bad_number() < restored_index())
      "equality" -> IO.inspect(bad_number() == restored_index())
      "max" -> IO.inspect(max(bad_number(), restored_index()))
      "int_neg" -> IO.inspect(-restored_index())
      "float_plus" -> IO.inspect(bad_number() + restored_float())
      "float_neg" -> IO.inspect(-restored_float())
      "abs" -> IO.inspect(abs(restored_index()))
      "sqrt" -> IO.inspect(:math.sqrt(restored_index()))
      "type" -> IO.inspect(is_number(restored_index()))
      "not" -> IO.inspect(not restored_bool())
      "strict" -> IO.inspect(:erlang.xor(bad_number() > 0, restored_bool()))
      "puts" -> IO.puts(restored_index())
      "inspect" -> IO.puts(inspect(restored_index()))
      _ -> IO.puts(to_string(restored_index()))
    end
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def sum_last do
    IO.inspect(restored_index() + bad_number())
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def compare_last do
    IO.inspect(restored_index() < bad_number())
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def lazy_write do
    IO.inspect(field() == :handler and restored_bool())
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  def put_last do
    IO.inspect(:maps.put(:handler, fall(), bad_map()))
    invoke(Map.fetch!(Map.new(pairs()), :handler))
  end
  defp maybe_set do
    if field() == :handler do
      Application.put_env(:my_app, :conditional, [handler: MyApp.Handler])
      Application.put_env(:my_app, :both, [handler: MyApp.Handler, handler: MyApp.Handler])
    else
      :ok
    end
  end
  def valid_last do
    maybe_set()
    invoke(Map.fetch!(Map.new(Application.fetch_env!(:my_app, :conditional)), :handler))
  end
  def missing_first do
    maybe_set()
    invoke(Keyword.fetch!(Application.fetch_env!(:my_app, :conditional), :handler))
  end
  defp both do
    maybe_set()
    Application.fetch_env!(:my_app, :both)
  end
  def both_first, do: invoke(Keyword.fetch!(both(), :handler))
  def both_last, do: invoke(Map.fetch!(Map.new(both()), :handler))
  def both_directions do
    list = both()
    invoke(Map.fetch!(Map.new(list), :handler))
    invoke(Keyword.fetch!(list, :handler))
  end

  # Enum.fetch wraps a successful list element in {:ok, value}.
  def fetched do
    {:ok, m} = Enum.fetch(mods(), 0)
    invoke(m)
  end
  def fetched_bad do
    {:ok, m} = Enum.fetch(mods(), -1)
    invoke(m)
  end
  def fetched_data do
    {:ok, m} = Enum.fetch(mods(), 1)
    IO.inspect(m)
  end
  defp from_end(xs) do
    {:ok, m} = Enum.fetch(xs, -2)
    m
  end
  def fetched_middle, do: invoke(from_end(triple()))
  def fetched_same, do: invoke(from_end(Application.fetch_env!(:my_app, :same)))
  def fetched_missing do
    case Enum.fetch(mods(), 99) do
      {:ok, m} -> invoke(m)
      _ -> :error
    end
  end
  def fetched_index do
    {:ok, m} = Enum.fetch(mods(), String.to_integer(System.get_env("I", "0")))
    invoke(m)
  end
  def fetched_write do
    Application.put_env(:my_app, :mods, [MyApp.Handler, Missing.Label])
    {:ok, m} = Enum.fetch(mods(), 0)
    invoke(m)
  end
  defp save_fetched(m) do
    Application.put_env(:my_app, :handler, m)
    invoke(Application.fetch_env!(:my_app, :handler))
  end
  def fetched_good do
    {:ok, m} = Enum.fetch([Missing.Label, MyApp.Handler], 1)
    save_fetched(m)
  end
  def fetched_unused do
    {:ok, m} = Enum.fetch([MyApp.Handler, field()], 0)
    save_fetched(m)
  end
  def fetched_dynamic do
    {:ok, m} = Enum.fetch([MyApp.Handler, field()], -1)
    save_fetched(m)
  end
  def fetched_late do
    {:ok, m} = Enum.fetch([Missing.Label, MyApp.Handler], 1)
    save_fetched(m)
    save_fetched(field())
  end
  def fetched_direct do
    {:ok, m} = Enum.fetch([Missing.Label, MyApp.Handler], 1)
    Application.put_env(:my_app, :handler, m)
    invoke(Application.fetch_env!(:my_app, :handler))
  end
  defp prepend(m, rest), do: [m | rest]
  defp fetched_head(xs) do
    {:ok, m} = Enum.fetch(xs, 0)
    m
  end
  def fetched_cons do
    xs = if field() == :left do
      [MyApp.Handler]
    else
      prepend(field(), [MyApp.Handler])
    end
    save_fetched(fetched_head(xs))
  end
  def fetched_reverse do
    xs = if field() == :left do
      [MyApp.Handler]
    else
      Enum.reverse([MyApp.Handler, field()])
    end
    save_fetched(fetched_head(xs))
  end
  def fetched_other_call do
    {:ok, m} = Enum.fetch([Missing.Label, MyApp.Handler], 1)
    save_fetched(m)
    save_fetched(Missing.Later)
  end

  defp turn(xs), do: Enum.reverse(xs)
  defp turned_head(xs), do: hd(Enum.reverse(xs))
  def turned, do: invoke(hd(turn(Application.fetch_env!(:my_app, :reverse))))
  def turned_bad, do: invoke(turned_head(mods()))
  def turned_twice, do: invoke(turned_head(turn(mods())))
  def turned_tail, do: invoke(hd(tl(turn(mods()))))
  def tail_turned, do: invoke(hd(turn(tl(mods()))))
  def turned_data, do: IO.inspect(turn(mods()))
  def copied, do: invoke(hd(Enum.to_list(mods())))
  def copied_bad, do: invoke(List.last(Enum.to_list(mods())))
  def turned_unknown do
    Application.put_env(:my_app, :mods, [MyApp.Handler, field()])
    invoke(turned_head(mods()))
  end
  def turned_fetch do
    {:ok, m} = Enum.fetch(turn(triple()), 0)
    invoke(m)
  end

  def taken, do: invoke(hd(Enum.take(mods(), 1)))
  def taken_bad, do: invoke(hd(Enum.take(mods(), -1)))
  def taken_wide, do: invoke(List.last(Enum.take(triple(), -999)))
  def taken_data, do: IO.inspect(Enum.take(mods(), 0))
  def dropped, do: invoke(hd(Enum.drop(mods(), -1)))
  def dropped_bad, do: invoke(hd(Enum.drop(mods(), 1)))
  def dropped_unknown, do: invoke(hd(Enum.drop(mods(), String.to_integer(System.get_env("I", "0")))))
  defp two_then_one(xs), do: Enum.drop(Enum.take(xs, 2), 1)
  def sliced, do: invoke(hd(two_then_one(Application.fetch_env!(:my_app, :reverse))))
  def sliced_write do
    Application.put_env(:my_app, :mods, [MyApp.Handler, field()])
    invoke(hd(two_then_one(mods())))
  end
end
