# ExNative's own Kernel: the macros of Kernel that the expander does not
# expand itself. They are written from Kernel's documentation and from
# the expansion Elixir's compiler records for them, not adapted from
# Elixir's kernel.ex. The expander expands this module as Elixir expands
# its own Kernel, without Kernel's imports: so its code calls Erlang's
# functions by name, and the code its macros build carries no imports.
# Each macro builds its code itself, with the metadata Elixir's
# expansion records for it. A shape no case has compared with Elixir's
# expansion raises, which stops the expander rather than guess.
defmodule Kernel do
  # Truthiness: `case` clauses on whether a value is false or nil.

  # `x when x === false or x === nil -> body`, its guard generated.
  defp falsy_clause(body) do
    generated = [generated: true]
    x = {:x, generated, Kernel}
    strict_equal = fn value -> {{:., generated, [:erlang, :"=:="]}, generated, [x, value]} end
    either = {{:., generated, [:erlang, :orelse]}, generated, [strict_equal.(false), strict_equal.(nil)]}
    {:->, [], [[{:when, [], [{:x, [], Kernel}, either]}], body]}
  end

  defp clause(pattern, body), do: {:->, [], [[pattern], body]}

  defp anything, do: {:_, [], Kernel}

  # `case value`, checked as `kind`, whose falsy clause comes first.
  defp truthiness(kind, value, falsy, truthy) do
    meta = [optimize_boolean: true, type_check: {:case, kind}]
    {:case, meta, [value, [do: [falsy_clause(falsy), clause(anything(), truthy)]]]}
  end

  # Stops the expander on a shape no case has compared yet.
  defp unverified(what), do: :erlang.error({:unverified_kernel_shape, what})

  defp context(caller), do: :maps.get(:context, caller, nil)

  # `if(condition, do: a, else: b)`: `a` when the condition is truthy, else `b`.
  defmacro if(condition, [do: do_clause]), do: truthiness(:if, condition, nil, do_clause)

  defmacro if(condition, [do: do_clause, else: else_clause]) do
    truthiness(:if, condition, else_clause, do_clause)
  end

  # `unless(condition, do: a, else: b)`: `a` when the condition is falsy, else `b`.
  defmacro unless(condition, [do: do_clause]), do: truthiness(:unless, condition, do_clause, nil)

  defmacro unless(condition, [do: do_clause, else: else_clause]) do
    truthiness(:unless, condition, do_clause, else_clause)
  end

  # The comparisons, which `!` negates as booleans.
  defp comparison?(op), do: :lists.member(op, [:==, :!=, :===, :!==, :<, :>, :<=, :>=])

  # Calls that may return a boolean, whose negation no case has compared.
  defp boolean_call?(op) when :erlang.is_atom(op) do
    case :lists.member(op, [:and, :or, :not, :in, :=~, :&&, :||]) do
      true -> true
      false -> type_check?(:erlang.atom_to_binary(op))
    end
  end

  defp boolean_call?(_), do: false

  defp type_check?(<<"is_", _::binary>>), do: true
  defp type_check?(_), do: false

  # `!value`: true when the value is falsy, else false.
  defmacro !(value) do
    case value do
      {:!, _, [inner]} ->
        meta = [optimize_boolean: true, type_check: {:case, :"!!"}]
        {:case, meta, [inner, [do: [falsy_clause(false), clause(anything(), true)]]]}

      {op, _, [_, _]} ->
        case comparison?(op) do
          true ->
            meta = [optimize_boolean: true, type_check: {:case, :!}]
            {:case, meta, [value, [do: [clause(false, true), clause(true, false)]]]}

          false ->
            negated(value, op)
        end

      {op, _, args} when :erlang.is_list(args) ->
        negated(value, op)

      _ ->
        truthiness(:!, value, true, false)
    end
  end

  defp negated(value, op) do
    case boolean_call?(op) do
      true -> unverified({:!, op})
      false -> truthiness(:!, value, true, false)
    end
  end

  # `left && right`: `right` when `left` is truthy, else `left`.
  defmacro left && right do
    case context(__CALLER__) do
      nil ->
        x = {:x, [], Kernel}
        meta = [type_check: {:case, :&&}]
        {:case, meta, [left, [do: [falsy_clause(x), clause(anything(), right)]]]}

      other ->
        unverified({:&&, other})
    end
  end

  # `left || right`: `left` when it is truthy, else `right`.
  defmacro left || right do
    case context(__CALLER__) do
      nil ->
        x = {:x, [], Kernel}
        meta = [type_check: {:case, :||}]
        {:case, meta, [left, [do: [falsy_clause(right), clause(x, x)]]]}

      other ->
        unverified({:||, other})
    end
  end

  # Booleans, strictly: an operand that is not a boolean raises badbool.

  # `case left`, checked as `op`, with a generated clause that raises
  # badbool for an operand that is not a boolean.
  defp strictly(op, left, clauses) do
    generated = [generated: true]
    other = {:other, generated, Kernel}
    reason = {:{}, generated, [:badbool, op, other]}
    raise = {{:., generated, [:erlang, :error]}, generated, [reason]}
    otherwise = {:->, generated, [[other], raise]}
    meta = [optimize_boolean: true, type_check: {:case, op}]
    {:case, meta, [left, [do: :lists.append(clauses, [otherwise])]]}
  end

  # `left and right`: `right` when `left` is true, false when it is false.
  defmacro left and right do
    case context(__CALLER__) do
      :guard -> {{:., [], [:erlang, :andalso]}, [], [left, right]}
      nil -> strictly(:and, left, [clause(false, false), clause(true, right)])
      other -> unverified({:and, other})
    end
  end

  # `left or right`: true when `left` is true, `right` when it is false.
  defmacro left or right do
    case context(__CALLER__) do
      :guard -> {{:., [], [:erlang, :orelse]}, [], [left, right]}
      nil -> strictly(:or, left, [clause(false, right), clause(true, true)])
      other -> unverified({:or, other})
    end
  end

  # Pipes and conversions.

  # The calls a value can be piped into as the first argument.
  defp pipeable?({:., _, [_, right]}) when :erlang.is_atom(right), do: true
  defp pipeable?({:., _, [_]}), do: true

  defp pipeable?(name) when :erlang.is_atom(name) do
    not_special = [:fn, :__aliases__, :%{}, :%, :{}, :<<>>, :__block__, :&, :unquote, :unquote_splicing, :quote, :"::", :=, :|>]
    case :lists.member(name, not_special) do
      true -> false
      false -> true
    end
  end

  defp pipeable?(_), do: false

  # `left |> right`: the call `right` with `left` as its first argument.
  defmacro left |> right do
    case right do
      {call, meta, args} when :erlang.is_list(args) ->
        case pipeable?(call) do
          true -> {call, meta, [left | args]}
          false -> unverified({:|>, call})
        end

      _ ->
        unverified({:|>, :no_call})
    end
  end

  # `to_string(value)`: the value as a string, by `String.Chars`, whose
  # call expansion rewrites to the string itself for a literal string.
  defmacro to_string(value), do: {{:., [], [String.Chars, :to_string]}, [], [value]}

  # A segment of `<>`: a literal binary as it is, anything else a binary.
  defp segment({:<>, _, [_, _]} = nested), do: unverified({:<>, :nested, nested})
  defp segment(binary) when :erlang.is_binary(binary), do: binary
  defp segment(other), do: {:"::", [], [other, {:binary, [], nil}]}

  # The segments of a chain `a <> b <> c`, which nests to the right.
  defp segments({:<>, _, [left, right]}), do: [segment(left) | segments(right)]
  defp segments(last), do: [segment(last)]

  # `left <> right`: the two binaries, one after the other, a chain of
  # them as one binary.
  defmacro left <> right, do: {:<<>>, [], [segment(left) | segments(right)]}

  # Membership.

  # `left in right`: whether `left` is an element of `right`, a list or
  # a range, or else an enumerable.
  defmacro left in right, do: membership(context(__CALLER__), left, right)

  defp membership(nil, left, [_ | _] = right), do: {{:., [], [:lists, :member]}, [], [left, right]}
  defp membership(:guard, left, [only]), do: {:===, [], [left, only]}

  defp membership(:guard, left, [first | rest]) do
    either = fn value, acc -> {:or, [], [acc, {:===, [], [left, value]}]} end
    :lists.foldl(either, {:===, [], [left, first]}, rest)
  end

  defp membership(nil, left, {:.., _, [first, last]}), do: in_range(left, first, last)
  defp membership(:guard, left, {:.., _, [first, last]}), do: in_range(left, first, last)

  defp membership(nil, left, {name, _, context} = right)
       when :erlang.is_atom(name) and :erlang.is_atom(context) do
    {{:., [], [Enum, :__in__]}, [], [left, right]}
  end

  defp membership(context, _left, right), do: unverified({:in, context, right})

  # `is_integer(x) and (x >= first and x <= last)`, of a variable and
  # integer bounds, by Kernel's `and` called remotely, generated.
  defp in_range({name, _, context} = x, first, last)
       when :erlang.is_atom(name) and :erlang.is_atom(context) do
    case integers?([first, last]) do
      true ->
        generated = [generated: true]
        both = fn left, right -> {{:., [], [Kernel, :and]}, generated, [left, right]} end
        bounds = both.({:>=, [], [x, first]}, {:<=, [], [x, last]})
        both.({:is_integer, generated, [x]}, bounds)

      false ->
        unverified({:in, :range, first, last})
    end
  end

  defp in_range(x, first, last), do: unverified({:in, :range, x, first, last})

  # Ranges.

  defp range(first, last, step) do
    {:%, [], [Range, {:%{}, [], [first: integer(first), last: integer(last), step: integer(step)]}]}
  end

  # An integer, or a negated one, `-1`, as its value.
  defp integer({:-, _, [value]}) when :erlang.is_integer(value), do: :erlang.-(value)
  defp integer(value), do: value

  defp integers?(values) do
    :lists.all(fn value -> :erlang.is_integer(integer(value)) end, values)
  end

  # Operands `Range.new` takes as they are: integers and variables.
  # Elixir's `..` expands any other operand before it runs, so a macro
  # there takes the module's counter before `..` does, which needs the
  # expander to answer `Macro.expand/2` as a macro runs.
  defp plain?(values) do
    :lists.all(
      fn
        {name, _, context} when :erlang.is_atom(name) and :erlang.is_atom(context) -> true
        value -> :erlang.is_integer(integer(value))
      end,
      values
    )
  end

  defp new_range(operands) do
    case plain?(operands) do
      true -> {{:., [], [Range, :new]}, [], operands}
      false -> unverified({:.., :operands, operands})
    end
  end

  # `first..last`: the range from `first` to `last`, by 1.
  defmacro first..last do
    case {context(__CALLER__), integers?([first, last])} do
      {nil, true} -> range(first, last, 1)
      {nil, false} -> new_range([first, last])
      other -> unverified({:.., other})
    end
  end

  # `first..last//step`: the range from `first` to `last`, by `step`.
  defmacro first..last//step do
    case {context(__CALLER__), integers?([first, last, step])} do
      {nil, true} -> range(first, last, step)
      {nil, false} -> new_range([first, last, step])
      other -> unverified({:"..//", other})
    end
  end
end
