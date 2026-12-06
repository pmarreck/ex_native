Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.List do
  import Kernel, except: [if: 2, and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2, or: 2]

  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  # Default arities are explicit so the frontend can compile their definitions.
  def first(list), do: first(list, nil)
  def first([head | _], _default), do: head
  def first([], default), do: default

  def first!([head | _]), do: head
  def first!([]), do: :erlang.error(ArgumentError.exception("attempted to get the first element of an empty list"))

  def last(list), do: last(list, nil)
  def last([], default), do: default
  def last([head], _default), do: head
  def last([_ | rest], default), do: last(rest, default)

  def last!([]), do: :erlang.error(ArgumentError.exception("attempted to get the last element of an empty list"))
  def last!([head]), do: head
  def last!([_ | rest]), do: last!(rest)

  def improper?(list) when is_list(list), do: improper_tail?(list)
  defp improper_tail?([]), do: false
  defp improper_tail?([_ | rest]), do: improper_tail?(rest)
  defp improper_tail?(_), do: true

  def wrap(nil), do: []
  def wrap(value) when is_list(value), do: value
  def wrap(value), do: [value]

  def duplicate(value, count), do: :lists.duplicate(count, value)
  def flatten(list), do: :lists.flatten(list)
  def flatten(list, tail), do: :lists.flatten(list, tail)

  def delete(list, element), do: :lists.delete(element, list)
  def foldl(list, accumulator, fun), do: :lists.foldl(fun, accumulator, list)
  def foldr(list, accumulator, fun), do: :lists.foldr(fun, accumulator, list)

  def starts_with?(list, prefix), do: :lists.prefix(prefix, list)
  def ends_with?(list, suffix), do: :lists.suffix(suffix, list)

  def keydelete(list, key, index), do: :lists.keydelete(key, index + 1, list)
  def keyfind(list, key, index), do: keyfind(list, key, index, nil)
  def keyfind(list, key, index, default) do
    case :lists.keyfind(key, index + 1, list) do
      false -> default
      tuple -> tuple
    end
  end

  def keyfind!(list, key, index) do
    case :lists.keyfind(key, index + 1, list) do
      false ->
        message =
          :erlang.iolist_to_binary(["key ", inspect(key), " at position ", Integer.to_string(index),
                                    " not found in: ", inspect(list)])
        :erlang.error(%KeyError{key: key, term: list, message: message})
      tuple -> tuple
    end
  end

  def keymember?(list, key, index), do: :lists.keymember(key, index + 1, list)
  def keyreplace(list, key, index, replacement), do: :lists.keyreplace(key, index + 1, list, replacement)
  def keystore(list, key, index, replacement), do: :lists.keystore(key, index + 1, list, replacement)

  def keytake(list, key, index) do
    case :lists.keytake(key, index + 1, list) do
      false -> nil
      {:value, item, remaining} -> {item, remaining}
    end
  end

  def keysort(list, index) do
    if index === 0,
      do: :exnative_bif.keysort_first(list, &keysort_first/1),
      else: :lists.keysort(index + 1, list)
  end

  defp keysort_first(list), do: :lists.keysort(1, list)
  def keysort(list, index, sorter) do
    case sorter do
      :asc -> keysort(list, index)
      :desc -> :lists.reverse(keysort(:lists.reverse(list), index))
      compare when is_function(compare, 2) ->
        position = index + 1
        :lists.sort(fn x, y -> compare.(:erlang.element(position, x), :erlang.element(position, y)) end, list)

      {:asc, module} -> keysort_by_module(list, index, module, :gt)
      {:desc, module} -> keysort_by_module(list, index, module, :lt)
      _module -> keysort_by_module(list, index, sorter, :gt)
    end
  end

  defp keysort_by_module([_, _ | _] = list, index, module, after_tag) do
    {left, right} = :lists.split(div(length(list), 2), list)
    left = keysort_by_module(left, index, module, after_tag)
    right = keysort_by_module(right, index, module, after_tag)
    merge_by_module(left, right, index + 1, module, after_tag, [])
  end

  defp keysort_by_module(list, _index, _module, _after_tag), do: list

  defp merge_by_module([a | rest_a] = left, [b | rest_b] = right, position, module, after_tag, reversed) do
    order = module.compare(:erlang.element(position, a), :erlang.element(position, b))

    if order == after_tag do
      merge_by_module(left, rest_b, position, module, after_tag, [b | reversed])
    else
      merge_by_module(rest_a, right, position, module, after_tag, [a | reversed])
    end
  end

  defp merge_by_module([], right, _position, _module, _after_tag, reversed),
    do: :lists.reverse(reversed, right)

  defp merge_by_module(left, [], _position, _module, _after_tag, reversed),
    do: :lists.reverse(reversed, left)

  def delete_at(list, index) do
    {_removed, remaining} = pop_at(list, index)
    remaining
  end

  def insert_at(list, index, value) do
    position =
      if index < 0 do
        shifted = length(list) + index + 1
        if shifted < 0, do: 0, else: shifted
      else
        index
      end

    insert(list, position, value)
  end

  defp insert(list, 0, value), do: [value | list]
  defp insert([], _position, value), do: [value]
  defp insert([item | rest], position, value), do: [item | insert(rest, position - 1, value)]

  def pop_at(list, index), do: pop_at(list, index, nil)
  def pop_at(list, index, default) do
    position = position(list, index)
    if position < 0, do: {default, list}, else: pop(list, position, default)
  end

  defp pop([], _position, default), do: {default, []}
  defp pop([item | rest], 0, _default), do: {item, rest}
  defp pop([item | rest], position, default) do
    {result, remaining} = pop(rest, position - 1, default)
    {result, [item | remaining]}
  end

  def replace_at(list, index, value), do: update_at(list, index, fn _ -> value end)
  def update_at(list, index, fun) do
    position = position(list, index)
    if position < 0, do: list, else: update(list, position, fun)
  end

  defp update([], _position, _fun), do: []
  defp update([item | rest], 0, fun), do: [fun.(item) | rest]
  defp update([item | rest], position, fun), do: [item | update(rest, position - 1, fun)]

  defp position(list, index) do
    if index < 0, do: length(list) + index, else: index
  end

  def ascii_printable?(list), do: ascii_printable?(list, :infinity)
  def ascii_printable?(list, :infinity) when is_list(list), do: printable(list)
  def ascii_printable?(list, limit) when is_list(list) and is_integer(limit) and limit >= 0,
    do: printable(list, limit)

  defp printable([head | rest]) do
    case ascii?(head) do
      true -> printable(rest)
      false -> false
    end
  end
  defp printable([]), do: true
  defp printable(_), do: false

  defp printable(_list, 0), do: true
  defp printable([head | rest], limit) do
    case ascii?(head) do
      true -> printable(rest, limit - 1)
      false -> false
    end
  end
  defp printable([], _limit), do: true
  defp printable(_list, _limit), do: false

  defp ascii?(value) when is_integer(value) and value >= 32 and value <= 126, do: true
  defp ascii?(value) when is_integer(value) and value >= 7 and value <= 13, do: true
  defp ascii?(27), do: true
  defp ascii?(_), do: false

  def to_atom(list), do: :erlang.list_to_atom(list)
  def to_existing_atom(list), do: :erlang.list_to_existing_atom(list)
  def to_float(list), do: :erlang.list_to_float(list)
  def to_integer(list), do: :erlang.list_to_integer(list)
  def to_integer(list, base), do: :erlang.list_to_integer(list, base)
  def to_tuple(list), do: :erlang.list_to_tuple(list)

  # Retain the pin's undocumented compatibility export.
  def zip(lists), do: Enum.zip(zip_lists(lists))

  defp zip_lists([]), do: []
  defp zip_lists([items | rest]) when is_list(items), do: [items | zip_lists(rest)]
  defp zip_lists([items | rest]) when is_tuple(items),
    do: [:erlang.tuple_to_list(items) | zip_lists(rest)]

  def to_string(list) when is_list(list) do
    try do
      conversion(:unicode.characters_to_binary(list))
    rescue
      ArgumentError -> conversion_argument(list, "string", "must either be empty or only\ncontain the following elements:", "")
    end
  end

  def to_charlist(list) when is_list(list) do
    try do
      conversion(:unicode.characters_to_list(list))
    rescue
      ArgumentError -> conversion_argument(list, "charlist", "must contain only:", "or ")
    end
  end

  defp conversion({:error, encoded, rest}),
    do: :erlang.error(UnicodeConversionError.exception(encoded: encoded, rest: rest, kind: :invalid))

  defp conversion({:incomplete, encoded, rest}),
    do: :erlang.error(UnicodeConversionError.exception(encoded: encoded, rest: rest, kind: :incomplete))

  defp conversion(value), do: value

  defp conversion_argument(list, target, description, alternative) do
    message =
      :erlang.iolist_to_binary([
        "cannot convert the given list to a ", target, ".\n\n",
        "To be converted to a ", target, ", a list ", description, "\n\n",
        "  * strings\n  * integers representing Unicode code points\n",
        "  * ", alternative, "a list containing one of these three elements\n\n",
        "Please check the given list or call inspect/1 to get the list representation, got:\n\n",
        inspect(list), "\n"
      ])

    :erlang.error(ArgumentError.exception(message))
  end

  def myers_difference(left, right), do: edit_script(left, right, nil)
  def myers_difference(left, right, nested) when is_function(nested, 2),
    do: edit_script(left, right, nested)

  defp edit_script(left, right, nested) when is_list(left) and is_list(right) do
    first = match_prefix({left, right, 0, []}, nested)
    case first do
      {[], [], _, edits} -> finish_edits(edits, [])
      {[], remaining, _, edits} -> finish_edits(edits, [{:ins, remaining}])
      {remaining, [], _, edits} -> finish_edits(edits, [{:del, remaining}])
      _ -> find_edits(1, %{0 => first}, nested)
    end
  end

  # Keep the furthest state on each diagonal of the edit graph. Equal
  # elements extend that state without increasing the edit distance.
  defp find_edits(distance, previous, nested) do
    case edit_diagonals(-distance, distance, previous, %{}, nested) do
      {:done, edits} -> finish_edits(edits, [])
      {:next, frontier} -> find_edits(distance + 1, frontier, nested)
    end
  end

  defp edit_diagonals(diagonal, limit, _previous, frontier, _nested) when diagonal > limit,
    do: {:next, frontier}

  defp edit_diagonals(diagonal, limit, previous, frontier, nested) do
    added = insert_edit(Map.get(previous, diagonal + 1))
    removed = delete_edit(Map.get(previous, diagonal - 1))

    case further(added, removed) do
      nil -> edit_diagonals(diagonal + 1, limit, previous, frontier, nested)
      state ->
        case match_prefix(state, nested) do
          {[], [], _, edits} -> {:done, edits}
          next -> edit_diagonals(diagonal + 1, limit, previous, Map.put(frontier, diagonal, next), nested)
        end
    end
  end

  defp further(nil, second), do: second
  defp further(first, nil), do: first
  defp further({_, _, a, _} = first, {_, _, b, _}) when a >= b, do: first
  defp further(_first, second), do: second

  defp match_prefix({[item | left], [item | right], index, edits}, nested),
    do: match_prefix({left, right, index + 1, edit(edits, :eq, item)}, nested)

  defp match_prefix({[a | left], [b | right], index, edits} = state, nested)
       when is_function(nested) do
    case nested.(a, b) do
      nil -> state
      script -> match_prefix({left, right, index + 1, [{:diff, script} | edits]}, nested)
    end
  end

  defp match_prefix(state, _nested), do: state

  defp insert_edit({left, [item | right], index, edits}), do: {left, right, index, edit(edits, :ins, item)}
  defp insert_edit(_), do: nil
  defp delete_edit({[item | left], right, index, edits}), do: {left, right, index + 1, edit(edits, :del, item)}
  defp delete_edit(_), do: nil

  defp edit([{tag, items} | rest], tag, item), do: [{tag, [item | items]} | rest]
  defp edit(edits, tag, item), do: [{tag, [item]} | edits]

  # When an insertion repeats the entire preceding match, join that match
  # to the following equal run. Process the script from the right so
  # overlapping opportunities retain the rightmost match.
  defp finish_edits([{:ins, same}, {:eq, same}, {tag, earlier} | rest], [{:eq, next} | result])
       when tag === :ins or tag === :del or tag === :diff do
    match = [{:eq, :lists.reverse(same, next)} | result]

    case tag do
      :ins -> finish_edits([{:ins, same ++ earlier} | rest], match)
      _ -> finish_edits([{tag, earlier} | rest], [{:ins, :lists.reverse(same)} | match])
    end
  end

  defp finish_edits([{:diff, script} | rest], result), do: finish_edits(rest, [{:diff, script} | result])
  defp finish_edits([{tag, reversed} | rest], result), do: finish_edits(rest, [{tag, :lists.reverse(reversed)} | result])
  defp finish_edits([], result), do: result

end
