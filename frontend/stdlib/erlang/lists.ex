Code.require_file("../../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Lists do
  import Kernel, except: [if: 2, and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2, or: 2]

  @moduledoc false
  # ExNative's own lists (decision 0010), written from Erlang's documented
  # behavior and observed results, and verified against Erlang's lists on
  # BEAM. The frontend exports it as :lists. It calls only Erlang built-in
  # functions, never library code.

  # Built-in functions in Erlang; ExNative defines them here.

  # Each raises the ArgumentError its BIF raises, through ExNative's
  # exnative_bif:argument_error/1, which reports the given argument lines
  # and takes them as a literal binary.

  # The intrinsic is native only: on BEAM, the frontend's compiler never
  # sees a definition of it.
  @compile {:no_warn_undefined, :exnative_bif}

  def keyfind(key, n, list) do
    key_arguments(n, list)
    keyfind_walk(key, n, list)
  end

  def keymember(key, n, list) do
    key_arguments(n, list)
    keyfind_walk(key, n, list) != false
  end

  def keysearch(key, n, list) do
    key_arguments(n, list)

    case keyfind_walk(key, n, list) do
      false -> false
      tuple -> {:value, tuple}
    end
  end

  # Key functions compare with ==, so 1 matches 1.0. The tuple test is a
  # guard, which native analysis narrows on, so a list that holds no tuple
  # of the needed size still compiles.
  defp key_match?(key, n, entry) when is_tuple(entry) and tuple_size(entry) >= n,
    do: :erlang.element(n, entry) == key

  defp key_match?(_key, _n, _entry), do: false

  defp keyfind_walk(key, n, [entry | rest]) do
    if key_match?(key, n, entry),
      do: entry,
      else: keyfind_walk(key, n, rest)
  end

  defp keyfind_walk(_key, _n, []), do: false
  defp keyfind_walk(_key, _n, _tail), do: :exnative_bif.argument_error("  * 3rd argument: not a proper list\n")

  # A valid position searches lazily, so an improper tail fails only if the
  # search reaches it. An invalid position also reports the list's shape.
  defp key_arguments(n, list) when is_integer(n) and n > 0x7FFFFFFFFFFFFFF do
    case list_shape(list) do
      :proper -> :exnative_bif.argument_error("")
      :improper -> :exnative_bif.argument_error("  * 3rd argument: not a proper list\n")
      :other -> :exnative_bif.argument_error("  * 3rd argument: not a list\n")
    end
  end

  defp key_arguments(n, list) when is_integer(n) and n > 0 and is_list(list), do: :ok
  defp key_arguments(n, _list) when is_integer(n) and n > 0, do: :exnative_bif.argument_error("  * 3rd argument: not a list\n")

  defp key_arguments(n, list) when is_integer(n) do
    case list_shape(list) do
      :proper -> :exnative_bif.argument_error("  * 2nd argument: out of range\n")
      :improper -> :exnative_bif.argument_error("  * 2nd argument: out of range\n  * 3rd argument: not a proper list\n")
      :other -> :exnative_bif.argument_error("  * 2nd argument: out of range\n  * 3rd argument: not a list\n")
    end
  end

  defp key_arguments(_n, list) do
    case list_shape(list) do
      :proper -> :exnative_bif.argument_error("  * 2nd argument: not an integer\n")
      :improper -> :exnative_bif.argument_error("  * 2nd argument: not an integer\n  * 3rd argument: not a proper list\n")
      :other -> :exnative_bif.argument_error("  * 2nd argument: not an integer\n  * 3rd argument: not a list\n")
    end
  end

  defp list_shape([]), do: :proper

  defp list_shape([_ | rest]) do
    case list_shape(rest) do
      :other -> :improper
      shape -> shape
    end
  end

  defp list_shape(_other), do: :other

  # member/2 compares exactly, so 1 does not match 1.0.
  def member(element, list) when is_list(list), do: member_walk(element, list)
  def member(_element, _list), do: :exnative_bif.argument_error("  * 2nd argument: not a list\n")

  defp member_walk(element, [head | rest]), do: head === element or member_walk(element, rest)
  defp member_walk(_element, []), do: false
  defp member_walk(_element, _tail), do: :exnative_bif.argument_error("  * 2nd argument: not a proper list\n")

  # The first list must be proper; the tail may be any term.
  def reverse(list, tail) when is_list(list), do: reverse_walk(list, tail)
  def reverse(_list, _tail), do: :exnative_bif.argument_error("  * 1st argument: not a list\n")

  defp reverse_walk([head | rest], tail), do: reverse_walk(rest, [head | tail])
  defp reverse_walk([], tail), do: tail
  defp reverse_walk(_improper, _tail), do: :exnative_bif.argument_error("  * 1st argument: not a proper list\n")

  def reverse([] = list), do: list
  def reverse([_] = list), do: list
  def reverse([a, b]), do: [b, a]
  def reverse([a, b | rest]), do: reverse(rest, [b, a])

  # Predicates and searches

  def all(pred, list) when is_function(pred, 1) do
    case list do
      [head | rest] -> all_walk(pred, [head | rest])
      [] -> true
    end
  end

  defp all_walk(pred, [head | rest]) do
    case pred.(head) do
      true -> all_walk(pred, rest)
      false -> false
    end
  end

  defp all_walk(_pred, []), do: true

  def any(pred, list) when is_function(pred, 1) do
    case list do
      [head | rest] -> any_walk(pred, [head | rest])
      [] -> false
    end
  end

  defp any_walk(pred, [head | rest]) do
    case pred.(head) do
      true -> true
      false -> any_walk(pred, rest)
    end
  end

  defp any_walk(_pred, []), do: false

  def search(pred, list) when is_function(pred, 1), do: search_walk(pred, list)

  defp search_walk(pred, [head | rest]) do
    case pred.(head) do
      true -> {:value, head}
      false -> search_walk(pred, rest)
    end
  end

  defp search_walk(_pred, []), do: false

  def prefix([head | rest1], [head | rest2]), do: prefix(rest1, rest2)
  def prefix([], list) when is_list(list), do: true
  def prefix([_ | _], list) when is_list(list), do: false

  def suffix(suffix, list) do
    delta = length(list) - length(suffix)
    delta >= 0 and nthtail(delta, list) === suffix
  end

  # Construction

  def append(lists) when is_list(lists), do: append_all(lists)

  defp append_all([list]), do: list
  defp append_all([list | rest]), do: list ++ append_all(rest)
  defp append_all([]), do: []

  def append(list1, list2), do: list1 ++ list2

  def subtract(list1, list2), do: list1 -- list2

  def concat(things), do: flatmap(&thing_to_list/1, things)

  defp thing_to_list(atom) when is_atom(atom), do: :erlang.atom_to_list(atom)
  defp thing_to_list(integer) when is_integer(integer), do: :erlang.integer_to_list(integer)
  defp thing_to_list(float) when is_float(float), do: :erlang.float_to_list(float)
  defp thing_to_list(list) when is_list(list), do: list

  def duplicate(n, element) when is_integer(n) and n >= 0, do: duplicate_build(n, element, [])

  defp duplicate_build(0, _element, acc), do: acc
  defp duplicate_build(n, element, acc), do: duplicate_build(n - 1, element, [element | acc])

  def seq(first, last)
      when is_integer(first) and is_integer(last) and first - 1 <= last,
      do: seq_down(last, first, [])

  defp seq_down(last, first, acc) when last >= first, do: seq_down(last - 1, first, [last | acc])
  defp seq_down(_last, _first, acc), do: acc

  def seq(first, last, increment)
      when is_integer(first) and is_integer(last) and is_integer(increment) and
             ((increment > 0 and first - increment <= last) or (increment < 0 and first - increment >= last)) do
    count = div(last - first + increment, increment)
    seq_step(first + (count - 1) * increment, increment, count, [])
  end

  def seq(same, same, 0) when is_integer(same), do: [same]

  def seq(first, last, increment) when is_integer(first) and is_integer(last) and is_integer(increment) do
    if last > first,
      do: :exnative_bif.argument_error("  * 3rd argument: not a positive increment\n"),
      else: :exnative_bif.argument_error("  * 3rd argument: not a negative increment\n")
  end

  # Each argument that is not an integer gets a line.
  def seq(first, last, increment) do
    case {is_integer(first), is_integer(last), is_integer(increment)} do
      {false, true, true} -> :exnative_bif.argument_error("  * 1st argument: not an integer\n")
      {true, false, true} -> :exnative_bif.argument_error("  * 2nd argument: not an integer\n")
      {true, true, false} -> :exnative_bif.argument_error("  * 3rd argument: not an integer\n")
      {false, false, true} -> :exnative_bif.argument_error("  * 1st argument: not an integer\n  * 2nd argument: not an integer\n")
      {false, true, false} -> :exnative_bif.argument_error("  * 1st argument: not an integer\n  * 3rd argument: not an integer\n")
      {true, false, false} -> :exnative_bif.argument_error("  * 2nd argument: not an integer\n  * 3rd argument: not an integer\n")
      {false, false, false} ->
        :exnative_bif.argument_error("  * 1st argument: not an integer\n  * 2nd argument: not an integer\n  * 3rd argument: not an integer\n")
    end
  end

  defp seq_step(_value, _increment, 0, acc), do: acc
  defp seq_step(value, increment, count, acc), do: seq_step(value - increment, increment, count - 1, [value | acc])

  def enumerate(list), do: enumerate(1, 1, list)
  def enumerate(index, list), do: enumerate(index, 1, list)

  def enumerate(index, step, list) when is_integer(index) and is_integer(step) and is_list(list),
    do: enumerate_walk(index, step, list)

  defp enumerate_walk(index, step, [head | rest]), do: [{index, head} | enumerate_walk(index + step, step, rest)]
  defp enumerate_walk(_index, _step, []), do: []

  # Access

  def last([element]), do: element
  def last([_ | rest]), do: last(rest)

  def nth(1, [head | _]), do: head
  def nth(n, [_ | rest]) when is_integer(n) and n > 1, do: nth(n - 1, rest)

  def nthtail(1, [_ | rest]), do: rest
  def nthtail(0, list) when is_list(list), do: list
  def nthtail(n, [_ | rest]) when is_integer(n) and n > 0, do: nthtail(n - 1, rest)

  def droplast([_]), do: []
  def droplast([head | rest]), do: [head | droplast(rest)]

  def sublist(list, length) when is_integer(length) and is_list(list), do: sublist_take(list, length)

  # The start position is walked first, so a start beyond the end gives []
  # whatever the length.
  def sublist(list, 1, length) when is_list(list) and is_integer(length) and length >= 0, do: sublist(list, length)
  def sublist([], start, _length) when is_integer(start) and start >= 2, do: []
  def sublist([_ | rest], start, length) when is_integer(start) and start >= 2, do: sublist(rest, start - 1, length)

  defp sublist_take([head | rest], length) when length > 0, do: [head | sublist_take(rest, length - 1)]
  defp sublist_take(_list, 0), do: []
  defp sublist_take(list, length) when is_list(list) and length > 0, do: []

  def split(n, list) when is_integer(n) and n >= 0 and is_list(list) do
    case split_walk(n, list, []) do
      {_, _} = halves -> halves
      :short -> :erlang.error(:badarg)
    end
  end

  def split(_n, _list), do: :erlang.error(:badarg)

  defp split_walk(0, rest, taken), do: {reverse_walk(taken, []), rest}
  defp split_walk(n, [head | rest], taken), do: split_walk(n - 1, rest, [head | taken])
  defp split_walk(_n, [], _taken), do: :short

  # Higher-order traversal

  def map(fun, list) when is_function(fun, 1) do
    case list do
      [head | rest] -> [fun.(head) | map_walk(fun, rest)]
      [] -> []
    end
  end

  defp map_walk(fun, [head | rest]), do: [fun.(head) | map_walk(fun, rest)]
  defp map_walk(_fun, []), do: []

  def flatmap(fun, list) when is_function(fun, 1), do: flatmap_walk(fun, list)

  defp flatmap_walk(fun, [head | rest]), do: fun.(head) ++ flatmap_walk(fun, rest)
  defp flatmap_walk(_fun, []), do: []

  def foldl(fun, acc, list) when is_function(fun, 2) do
    case list do
      [head | rest] -> foldl_walk(fun, fun.(head, acc), rest)
      [] -> acc
    end
  end

  defp foldl_walk(fun, acc, [head | rest]), do: foldl_walk(fun, fun.(head, acc), rest)
  defp foldl_walk(_fun, acc, []), do: acc

  def foldr(fun, acc, list) when is_function(fun, 2), do: foldr_walk(fun, acc, list)

  defp foldr_walk(fun, acc, [head | rest]), do: fun.(head, foldr_walk(fun, acc, rest))
  defp foldr_walk(_fun, acc, []), do: acc

  def foreach(fun, list) when is_function(fun, 1), do: foreach_walk(fun, list)

  defp foreach_walk(fun, [head | rest]) do
    fun.(head)
    foreach_walk(fun, rest)
  end

  defp foreach_walk(_fun, []), do: :ok

  def mapfoldl(fun, acc, list) when is_function(fun, 2), do: mapfoldl_walk(fun, acc, list)

  defp mapfoldl_walk(fun, acc, [head | rest]) do
    {mapped, acc} = fun.(head, acc)
    {mapped_rest, acc} = mapfoldl_walk(fun, acc, rest)
    {[mapped | mapped_rest], acc}
  end

  defp mapfoldl_walk(_fun, acc, []), do: {[], acc}

  def mapfoldr(fun, acc, list) when is_function(fun, 2), do: mapfoldr_walk(fun, acc, list)

  defp mapfoldr_walk(fun, acc, [head | rest]) do
    {mapped_rest, acc} = mapfoldr_walk(fun, acc, rest)
    {mapped, acc} = fun.(head, acc)
    {[mapped | mapped_rest], acc}
  end

  defp mapfoldr_walk(_fun, acc, []), do: {[], acc}

  def filter(pred, list) when is_function(pred, 1), do: filter_walk(pred, list)

  # Erlang filters with a list comprehension: a filter value that is not a
  # boolean raises {bad_filter, Value}, and a list that is not one, or an
  # improper tail, raises {bad_generator, Term}.
  defp filter_walk(pred, [head | rest]) do
    case pred.(head) do
      true -> [head | filter_walk(pred, rest)]
      false -> filter_walk(pred, rest)
      other -> :erlang.error({:bad_filter, other})
    end
  end

  defp filter_walk(_pred, []), do: []
  defp filter_walk(_pred, other), do: :erlang.error({:bad_generator, other})

  def filtermap(fun, list) when is_function(fun, 1), do: filtermap_walk(fun, list)

  defp filtermap_walk(fun, [head | rest]) do
    case fun.(head) do
      false -> filtermap_walk(fun, rest)
      true -> [head | filtermap_walk(fun, rest)]
      {true, value} -> [value | filtermap_walk(fun, rest)]
    end
  end

  defp filtermap_walk(_fun, []), do: []

  def zf(fun, list), do: filtermap(fun, list)

  def partition(pred, list) when is_function(pred, 1), do: partition_walk(pred, list, [], [])

  defp partition_walk(pred, [head | rest], yes, no) do
    case pred.(head) do
      true -> partition_walk(pred, rest, [head | yes], no)
      false -> partition_walk(pred, rest, yes, [head | no])
    end
  end

  # Base clauses that end in reverse/2 let native analysis seed the
  # recursive result type.
  defp partition_walk(_pred, [], yes, no), do: {reverse(yes, []), reverse(no, [])}

  def takewhile(pred, list) when is_function(pred, 1), do: takewhile_walk(pred, list)

  defp takewhile_walk(pred, [head | rest]) do
    case pred.(head) do
      true -> [head | takewhile_walk(pred, rest)]
      false -> []
    end
  end

  defp takewhile_walk(_pred, []), do: []

  def dropwhile(pred, list) when is_function(pred, 1), do: dropwhile_walk(pred, list)

  defp dropwhile_walk(pred, [head | rest] = list) do
    case pred.(head) do
      true -> dropwhile_walk(pred, rest)
      false -> list
    end
  end

  defp dropwhile_walk(_pred, []), do: []

  def splitwith(pred, list) when is_function(pred, 1), do: splitwith_walk(pred, list, [])

  defp splitwith_walk(pred, [head | rest] = list, taken) do
    case pred.(head) do
      true -> splitwith_walk(pred, rest, [head | taken])
      false -> {reverse_walk(taken, []), list}
    end
  end

  defp splitwith_walk(_pred, [], taken), do: {reverse(taken, []), []}

  def join(separator, [head | rest]), do: [head | join_rest(separator, rest)]
  def join(_separator, []), do: []

  defp join_rest(separator, [head | rest]), do: [separator, head | join_rest(separator, rest)]
  defp join_rest(_separator, []), do: []

  def delete(element, [element | rest]), do: rest
  def delete(element, [head | rest]), do: [head | delete(element, rest)]
  def delete(_element, []), do: []

  def flatten(list) when is_list(list), do: flatten_walk(list, [])
  def flatten(list, tail) when is_list(list) and is_list(tail), do: flatten_walk(list, tail)

  defp flatten_walk([head | rest], tail) when is_list(head), do: flatten_walk(head, flatten_walk(rest, tail))
  defp flatten_walk([head | rest], tail), do: [head | flatten_walk(rest, tail)]
  defp flatten_walk([], tail), do: tail

  def flatlength(list) when is_list(list), do: flatlength_walk(list, 0)

  defp flatlength_walk([head | rest], count) when is_list(head), do: flatlength_walk(rest, flatlength_walk(head, count))
  defp flatlength_walk([_ | rest], count), do: flatlength_walk(rest, count + 1)
  defp flatlength_walk([], count), do: count

  def sum(list), do: sum_walk(list, 0)

  defp sum_walk([head | rest], acc), do: sum_walk(rest, acc + head)
  defp sum_walk([], acc), do: acc

  def max([head | rest]), do: max_walk(rest, head)

  defp max_walk([head | rest], best) when head > best, do: max_walk(rest, head)
  defp max_walk([_ | rest], best), do: max_walk(rest, best)
  defp max_walk([], best), do: best

  def min([head | rest]), do: min_walk(rest, head)

  defp min_walk([head | rest], best) when head < best, do: min_walk(rest, head)
  defp min_walk([_ | rest], best), do: min_walk(rest, best)
  defp min_walk([], best), do: best

  # Tuples by key

  def keydelete(key, n, list) when is_integer(n) and n > 0, do: keydelete_walk(key, n, list)

  defp keydelete_walk(key, n, [entry | rest]) do
    if key_match?(key, n, entry),
      do: rest,
      else: [entry | keydelete_walk(key, n, rest)]
  end

  defp keydelete_walk(_key, _n, []), do: []

  def keyreplace(key, n, list, new) when is_integer(n) and n > 0 and is_tuple(new),
    do: keyreplace_walk(key, n, list, new)

  defp keyreplace_walk(key, n, [entry | rest], new) do
    if key_match?(key, n, entry),
      do: [new | rest],
      else: [entry | keyreplace_walk(key, n, rest, new)]
  end

  defp keyreplace_walk(_key, _n, [], _new), do: []

  def keystore(key, n, list, new) when is_integer(n) and n > 0 and is_tuple(new),
    do: keystore_walk(key, n, list, new)

  defp keystore_walk(key, n, [entry | rest], new) do
    if key_match?(key, n, entry),
      do: [new | rest],
      else: [entry | keystore_walk(key, n, rest, new)]
  end

  defp keystore_walk(_key, _n, [], new), do: [new]

  def keytake(key, n, list) when is_integer(n) and n > 0, do: keytake_walk(key, n, list, [])

  defp keytake_walk(key, n, [entry | rest], skipped) do
    if key_match?(key, n, entry),
      do: {:value, entry, reverse_walk(skipped, rest)},
      else: keytake_walk(key, n, rest, [entry | skipped])
  end

  defp keytake_walk(_key, _n, [], _skipped), do: false

  def keymap(fun, n, [tuple | rest]),
    do: [:erlang.setelement(n, tuple, fun.(:erlang.element(n, tuple))) | keymap(fun, n, rest)]

  def keymap(fun, n, []) when is_function(fun, 1) and is_integer(n) and n >= 1, do: []

  # Zips

  # A mode is :fail, :trim or {:pad, Defaults}. With :trim, zipping stops when
  # any list runs out; padding fills the missing elements of a list that ran
  # out, through a list comprehension in Erlang, so an improper rest raises
  # {bad_generator, Tail}.
  def zip(list1, list2), do: zip(list1, list2, :fail)

  def zip([head1 | rest1], [head2 | rest2], how), do: [{head1, head2} | zip(rest1, rest2, how)]
  def zip([], [], :fail), do: []
  def zip([], [], :trim), do: []
  def zip([], [], {:pad, _}), do: []
  def zip([], [_ | _], :trim), do: []
  def zip([_ | _], [], :trim), do: []
  def zip([], [_ | _] = rest2, {:pad, {pad1, _pad2}}), do: generate(rest2, &{pad1, &1})
  def zip([_ | _] = rest1, [], {:pad, {_pad1, pad2}}), do: generate(rest1, &{&1, pad2})

  defp generate([head | rest], fun), do: [fun.(head) | generate(rest, fun)]
  defp generate([], _fun), do: []
  defp generate(other, _fun), do: :erlang.error({:bad_generator, other})

  def zip3(list1, list2, list3), do: zip3(list1, list2, list3, :fail)

  def zip3([head1 | rest1], [head2 | rest2], [head3 | rest3], how),
    do: [{head1, head2, head3} | zip3(rest1, rest2, rest3, how)]

  def zip3([], [], [], :fail), do: []
  def zip3([], [], [], :trim), do: []
  def zip3([], [], [], {:pad, _}), do: []
  def zip3(rest1, rest2, rest3, :trim) when is_list(rest1) and is_list(rest2) and is_list(rest3), do: []

  def zip3([], [head2 | rest2], [head3 | rest3], {:pad, {pad1, _, _}} = how),
    do: [{pad1, head2, head3} | zip3([], rest2, rest3, how)]

  def zip3([head1 | rest1], [], [head3 | rest3], {:pad, {_, pad2, _}} = how),
    do: [{head1, pad2, head3} | zip3(rest1, [], rest3, how)]

  def zip3([head1 | rest1], [head2 | rest2], [], {:pad, {_, _, pad3}} = how),
    do: [{head1, head2, pad3} | zip3(rest1, rest2, [], how)]

  def zip3([], [], [_ | _] = rest3, {:pad, {pad1, pad2, _}}), do: generate(rest3, &{pad1, pad2, &1})
  def zip3([], [_ | _] = rest2, [], {:pad, {pad1, _, pad3}}), do: generate(rest2, &{pad1, &1, pad3})
  def zip3([_ | _] = rest1, [], [], {:pad, {_, pad2, pad3}}), do: generate(rest1, &{&1, pad2, pad3})

  def zipwith(fun, list1, list2), do: zipwith(fun, list1, list2, :fail)

  def zipwith(fun, [head1 | rest1], [head2 | rest2], how), do: [fun.(head1, head2) | zipwith(fun, rest1, rest2, how)]

  def zipwith(fun, [], [], :fail) when is_function(fun, 2), do: []
  def zipwith(fun, [], [], :trim) when is_function(fun, 2), do: []
  def zipwith(fun, [], [], {:pad, _}) when is_function(fun, 2), do: []

  def zipwith(fun, [], [_ | _], :trim) when is_function(fun, 2), do: []
  def zipwith(fun, [_ | _], [], :trim) when is_function(fun, 2), do: []
  def zipwith(fun, [], [_ | _] = rest2, {:pad, {pad1, _pad2}}), do: generate(rest2, &fun.(pad1, &1))
  def zipwith(fun, [_ | _] = rest1, [], {:pad, {_pad1, pad2}}), do: generate(rest1, &fun.(&1, pad2))

  def zipwith3(fun, list1, list2, list3), do: zipwith3(fun, list1, list2, list3, :fail)

  def zipwith3(fun, [head1 | rest1], [head2 | rest2], [head3 | rest3], how),
    do: [fun.(head1, head2, head3) | zipwith3(fun, rest1, rest2, rest3, how)]

  def zipwith3(fun, [], [], [], :fail) when is_function(fun, 3), do: []
  def zipwith3(fun, [], [], [], :trim) when is_function(fun, 3), do: []
  def zipwith3(fun, [], [], [], {:pad, _}) when is_function(fun, 3), do: []

  def zipwith3(fun, rest1, rest2, rest3, :trim)
      when is_function(fun, 3) and is_list(rest1) and is_list(rest2) and is_list(rest3),
      do: []

  def zipwith3(fun, [], [head2 | rest2], [head3 | rest3], {:pad, {pad1, _, _}} = how),
    do: [fun.(pad1, head2, head3) | zipwith3(fun, [], rest2, rest3, how)]

  def zipwith3(fun, [head1 | rest1], [], [head3 | rest3], {:pad, {_, pad2, _}} = how),
    do: [fun.(head1, pad2, head3) | zipwith3(fun, rest1, [], rest3, how)]

  def zipwith3(fun, [head1 | rest1], [head2 | rest2], [], {:pad, {_, _, pad3}} = how),
    do: [fun.(head1, head2, pad3) | zipwith3(fun, rest1, rest2, [], how)]

  def zipwith3(fun, [], [], [_ | _] = rest3, {:pad, {pad1, pad2, _}}), do: generate(rest3, &fun.(pad1, pad2, &1))
  def zipwith3(fun, [], [_ | _] = rest2, [], {:pad, {pad1, _, pad3}}), do: generate(rest2, &fun.(pad1, &1, pad3))
  def zipwith3(fun, [_ | _] = rest1, [], [], {:pad, {_, pad2, pad3}}), do: generate(rest1, &fun.(&1, pad2, pad3))

  def unzip(list), do: unzip_walk(list, [], [])

  defp unzip_walk([{a, b} | rest], as, bs), do: unzip_walk(rest, [a | as], [b | bs])
  defp unzip_walk([], as, bs), do: {reverse(as, []), reverse(bs, [])}

  def unzip3(list), do: unzip3_walk(list, [], [], [])

  defp unzip3_walk([{a, b, c} | rest], as, bs, cs), do: unzip3_walk(rest, [a | as], [b | bs], [c | cs])
  defp unzip3_walk([], as, bs, cs), do: {reverse(as, []), reverse(bs, []), reverse(cs, [])}

  # Duplicates

  def uniq(list) when is_list(list), do: uniq_walk(list, %{})

  defp uniq_walk([head | rest], seen) do
    if :erlang.is_map_key(head, seen),
      do: uniq_walk(rest, seen),
      else: [head | uniq_walk(rest, :maps.put(head, true, seen))]
  end

  defp uniq_walk([], _seen), do: []

  def uniq(fun, list) when is_function(fun, 1) and is_list(list), do: uniq_by(fun, list, %{})

  defp uniq_by(fun, [head | rest], seen) do
    key = fun.(head)

    if :erlang.is_map_key(key, seen),
      do: uniq_by(fun, rest, seen),
      else: [head | uniq_by(fun, rest, :maps.put(key, true, seen))]
  end

  defp uniq_by(_fun, [], _seen), do: []

  # Sorting and merging. Each sort checks the shape of its list on entry, as
  # Erlang's does, then sorts stably with a merge sort; comparators that
  # return neither boolean raise CaseClauseError.

  def sort([_, _ | _] = list), do: merge_sort(proper(list), &le/2)
  def sort([_] = list), do: list
  def sort([] = list), do: list

  def sort(fun, [_, _ | _] = list) when is_function(fun, 2), do: merge_sort(proper(list), fun)
  def sort(fun, [_] = list) when is_function(fun, 2), do: list
  def sort(fun, [] = list) when is_function(fun, 2), do: list

  def usort([_, _ | _] = list), do: dedup_equal(merge_sort(proper(list), &le/2))
  def usort([_] = list), do: list
  def usort([] = list), do: list

  def usort(fun, [_, _ | _] = list) when is_function(fun, 2), do: dedup_by(merge_sort(proper(list), fun), fun)
  def usort(fun, [_] = list) when is_function(fun, 2), do: list
  def usort(fun, [] = list) when is_function(fun, 2), do: list

  def keysort(n, list) when is_integer(n) and n > 0 do
    case list do
      [] -> list
      [_] -> list
      [_, _ | _] -> merge_sort(proper(list), key_le(n))
    end
  end

  def ukeysort(n, list) when is_integer(n) and n > 0 do
    case list do
      [] -> list
      [_] -> list
      [_, _ | _] -> dedup_key(merge_sort(proper(list), key_le(n)), n)
    end
  end

  defp le(a, b), do: a <= b
  defp key_le(n), do: fn a, b -> :erlang.element(n, a) <= :erlang.element(n, b) end

  # The list itself; an improper list matches no clause.
  defp proper(list), do: proper_walk(list, list)
  defp proper_walk([_ | rest], list), do: proper_walk(rest, list)
  defp proper_walk([], list), do: list

  # A stable merge sort: fun.(a, b) is true when a may come first.
  defp merge_sort([], _fun), do: []
  defp merge_sort([single], _fun), do: [single]

  defp merge_sort(list, fun) do
    {left, right} = halve(list, div(length(list), 2), [])
    merge2(merge_sort(left, fun), merge_sort(right, fun), fun)
  end

  defp halve(rest, 0, taken), do: {reverse_walk(taken, []), rest}
  defp halve([head | rest], n, taken), do: halve(rest, n - 1, [head | taken])

  defp dedup_equal(list), do: dedup_equal(list, [])
  defp dedup_equal([], reversed), do: reverse_walk(reversed, [])
  defp dedup_equal([a, b | rest], reversed) when a == b, do: dedup_equal([a | rest], reversed)
  defp dedup_equal([a | rest], reversed), do: dedup_equal(rest, [a | reversed])

  defp dedup_by(list, fun), do: dedup_by(list, fun, [])
  defp dedup_by([], _fun, reversed), do: reverse_walk(reversed, [])
  defp dedup_by([last], _fun, reversed), do: reverse_walk(reversed, [last])
  defp dedup_by([a, b | rest], fun, reversed) do
    case fun.(a, b) and fun.(b, a) do
      true -> dedup_by([a | rest], fun, reversed)
      false -> dedup_by([b | rest], fun, [a | reversed])
    end
  end

  defp dedup_key(list, n), do: dedup_key(list, n, [])
  defp dedup_key([], _n, reversed), do: reverse_walk(reversed, [])
  defp dedup_key([last], _n, reversed), do: reverse_walk(reversed, [last])
  defp dedup_key([a, b | rest], n, reversed) do
    if :erlang.element(n, a) == :erlang.element(n, b),
      do: dedup_key([a | rest], n, reversed),
      else: dedup_key([b | rest], n, [a | reversed])
  end

  # Two-list merges, as Erlang's: take_left.(h1, h2) is true when list1's
  # head goes first. The merged prefix accumulates in reverse, and the list
  # left over is reversed onto it with reverse/2, so an improper list raises
  # where Erlang's merges raise.
  # A merge with an empty list returns the other list as it is.
  defp merge2([], list2, _take_left), do: list2
  defp merge2(list1, [h2 | t2], take_left), do: reverse(merge2_left(list1, h2, t2, [], take_left), [])
  defp merge2(list1, [], _take_left), do: list1

  defp merge2_left([h1 | t1], h2, t2, acc, take_left) do
    case take_left.(h1, h2) do
      true -> merge2_left(t1, h2, t2, [h1 | acc], take_left)
      false -> merge2_right(h1, t1, t2, [h2 | acc], take_left)
    end
  end

  defp merge2_left([], h2, t2, acc, _take_left), do: reverse(t2, [h2 | acc])

  defp merge2_right(h1, t1, [h2 | t2], acc, take_left) do
    case take_left.(h1, h2) do
      true -> merge2_left(t1, h2, t2, [h1 | acc], take_left)
      false -> merge2_right(h1, t1, t2, [h2 | acc], take_left)
    end
  end

  defp merge2_right(h1, t1, [], acc, _take_left), do: reverse(t1, [h1 | acc])

  # Unique merges: an element of list2 that loses to the element just taken
  # from list1, and compares equal to it as same?.(h2, last) decides, is
  # dropped.
  defp umerge2([], list2, _take_left, _same?), do: list2
  defp umerge2(list1, [], _take_left, _same?), do: list1
  defp umerge2([h1 | t1], list2, take_left, same?), do: reverse(umerge2_right(h1, t1, list2, [], take_left, same?), [])

  defp umerge2_right(h1, t1, [h2 | t2], acc, take_left, same?) do
    case take_left.(h1, h2) do
      true -> umerge2_left(t1, h2, t2, [h1 | acc], h1, take_left, same?)
      false -> umerge2_right(h1, t1, t2, [h2 | acc], take_left, same?)
    end
  end

  defp umerge2_right(h1, t1, [], acc, _take_left, _same?), do: reverse(t1, [h1 | acc])

  defp umerge2_left([h1 | t1], h2, t2, acc, last, take_left, same?) do
    case take_left.(h1, h2) do
      true -> umerge2_left(t1, h2, t2, [h1 | acc], h1, take_left, same?)
      false -> umerge2_right(h1, t1, t2, unless_same(h2, last, acc, same?), take_left, same?)
    end
  end

  # Written out rather than through unless_same/4, so that native analysis
  # can seed the recursive result type from reverse/2.
  defp umerge2_left([], h2, t2, acc, last, _take_left, same?) do
    case same?.(h2, last) do
      true -> reverse(t2, acc)
      false -> reverse(t2, [h2 | acc])
    end
  end

  defp unless_same(h2, last, acc, same?) do
    case same?.(h2, last) do
      true -> acc
      false -> [h2 | acc]
    end
  end

  # keymerge reads list2's key first and ukeymerge list1's, as Erlang's do.
  defp key_take_left(n), do: fn h1, h2 -> (key2 = :erlang.element(n, h2); :erlang.element(n, h1) <= key2) end
  defp key_le_first(n), do: fn a, b -> :erlang.element(n, a) <= :erlang.element(n, b) end

  def merge(lists) when is_list(lists), do: merge_lists(lists)

  defp merge_lists([list | rest]) when is_list(list), do: merge2(list, merge_lists(rest), &le/2)
  defp merge_lists([]), do: []

  def merge(list1, list2) when is_list(list1) and is_list(list2), do: merge2(list1, list2, &le/2)

  def merge(fun, list1, list2) when is_function(fun, 2) and is_list(list1) and is_list(list2),
    do: merge2(list1, list2, fun)

  def merge3(list1, list2, list3), do: merge(list1, merge(list2, list3))

  def keymerge(n, list1, list2) when is_integer(n) and n > 0 and is_list(list1) and is_list(list2),
    do: merge2(list1, list2, key_take_left(n))

  def umerge(lists) when is_list(lists), do: umerge_lists(lists)

  defp umerge_lists([list | rest]) when is_list(list), do: umerge2(list, umerge_lists(rest), &le/2, &le/2)
  defp umerge_lists([]), do: []

  def umerge(list1, list2) when is_list(list1) and is_list(list2), do: umerge2(list1, list2, &le/2, &le/2)

  def umerge(fun, list1, list2) when is_function(fun, 2) and is_list(list1) and is_list(list2),
    do: umerge2(list1, list2, fun, fun)

  def umerge3(list1, list2, list3), do: umerge(list1, umerge(list2, list3))

  def ukeymerge(n, list1, list2) when is_integer(n) and n > 0 and is_list(list1) and is_list(list2),
    do: umerge2(list1, list2, key_le_first(n), key_le_first(n))

end
