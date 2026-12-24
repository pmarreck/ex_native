# ExNative's own Kernel: the macros of Kernel that the expander does not
# expand itself. They are written from Kernel's documentation and from
# the expansion Elixir's compiler records for them, not adapted from
# Elixir's kernel.ex. The expander expands this module as Elixir expands
# its own Kernel, without Kernel's imports: so its code calls Erlang's
# functions by name, and the code its macros build carries no imports.
# Each macro builds its code itself, with the metadata Elixir's
# expansion records for it. A shape no case has compared with Elixir's
# expansion raises, which stops the expander rather than guess.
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

defmacro if(_, _), do: :erlang.error(ArgumentError)

# `unless(condition, do: a, else: b)`: `a` when the condition is falsy, else `b`.
defmacro unless(condition, [do: do_clause]), do: truthiness(:unless, condition, do_clause, nil)

defmacro unless(condition, [do: do_clause, else: else_clause]) do
  truthiness(:unless, condition, do_clause, else_clause)
end

defmacro unless(_, _), do: :erlang.error(ArgumentError)

# The comparisons, which `!` negates as booleans.
defp comparison?(op), do: :lists.member(op, [:==, :!=, :===, :!==, :<, :>, :<=, :>=])

# Calls that may return a boolean, whose negation no case has compared.
defp boolean_call?(op) when :erlang.is_atom(op) do
  case :lists.member(op, [:and, :or, :not, :in]) do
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
    {name, meta, context} when :erlang.is_atom(name) and :erlang.is_atom(context) ->
      case pipeable?(name) do
        true -> {name, meta, [left]}
        false -> unverified({:|>, name})
      end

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

defmacro to_charlist(value), do: {{:., [], [List.Chars, :to_charlist]}, [], [value]}
defmacro to_char_list(value), do: {{:., [], [Kernel, :to_charlist]}, [], [value]}

defmacro then(value, fun), do: {{:., [], [fun]}, [], [value]}

# The two hygienic assignments in pinned Elixir carry the line of
# tap's template. The call and references take the caller's line.
defmacro tap(value, fun) do
  bind_fun = {:=, [], [{:fun, [line: 1404], Kernel}, fun]}
  bind_value = {:=, [], [{:value, [line: 1404], Kernel}, value]}
  ref = {:value, [], Kernel}
  call = {{:., [], [{:fun, [], Kernel}]}, [], [ref]}
  discard = {:=, [], [anything(), call]}
  {:__block__, [], [bind_fun, bind_value, {:__block__, [], [discard, ref]}]}
end

defmacro is_nil(value), do: {:==, [context: Kernel, imports: [{2, Kernel}]], [value, nil]}

defmacro is_non_struct_map(term) do
  case context(__CALLER__) do
    :guard ->
      unary = [context: Kernel, imports: [{1, Kernel}]]
      binary = [context: Kernel, imports: [{2, Kernel}]]
      key = {{:., [], [:erlang, :is_map_key]}, [], [:__struct__, term]}
      name = {{:., [], [:erlang, :map_get]}, [], [:__struct__, term]}
      struct = {:and, binary, [key, {:is_atom, unary, [name]}]}
      {:and, binary, [{:is_map, unary, [term]}, {:not, unary, [struct]}]}

    nil ->
      map = {:%{}, [], []}
      struct = {:%, [], [anything(), map]}
      clauses = [clause(struct, false), clause(map, true), clause(anything(), false)]
      {:case, [], [term, [do: clauses]]}

    other ->
      unverified({:is_non_struct_map, other})
  end
end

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

# Structs.

# `is_struct(term)`: whether the term is a map whose `__struct__` key
# holds an atom; in a guard, of the calls guards allow, two of them as
# Kernel's imports quoted them.
defmacro is_struct(term) do
  case context(__CALLER__) do
    :guard ->
      imported = [context: Kernel, imports: [{1, Kernel}]]
      map = {:is_map, imported, [term]}
      has_key = {{:., [], [:erlang, :is_map_key]}, [], [:__struct__, term]}
      name = {{:., [], [:erlang, :map_get]}, [], [:__struct__, term]}
      {:and, [], [{:and, [], [map, has_key]}, {:is_atom, imported, [name]}]}

    nil ->
      struct = {:%, [], [anything(), {:%{}, [], []}]}
      {:case, [], [term, [do: [clause(struct, true), clause(anything(), false)]]]}

    other ->
      unverified({:is_struct, other})
  end
end

# Paths: `data[key]...` by Access, or `data.field...` of maps.

# A path's data and its keys, outermost first, each `{:access, key}`
# or `{:field, name}`.
defp unnest({{:., _, [Access, :get]}, _, [data, key]}, keys) do
  unnest(data, [{:access, key} | keys])
end

defp unnest({{:., _, [data, name]}, meta, []} = path, keys) when :erlang.is_atom(name) do
  case :lists.keyfind(:no_parens, 1, meta) do
    {:no_parens, true} -> unnest(data, [{:field, name} | keys])
    false -> {path, keys}
  end
end

defp unnest(data, keys), do: {data, keys}

# The kind every key of a path shares, or `:mixed`.
defp kind_of([{kind, _} | rest]) do
  case :lists.all(fn {each, _} -> :erlang."=:="(each, kind) end, rest) do
    true -> kind
    false -> :mixed
  end
end

defp kind_of([]), do: :none

defp remote(module, function, args), do: {{:., [], [module, function]}, [], args}

defp fun(param, body), do: {:fn, [], [{:->, [], [[param], body]}]}

# A key's call: `Map.update!` of a field, or, getting and updating,
# `Access.get_and_update` of a key or `Map.get_and_update!` of a field.
defp call(:update, {:field, name}, data, fun), do: remote(Map, :update!, [data, name, fun])
defp call(:get_and_update, {:access, key}, data, fun), do: remote(Access, :get_and_update, [data, key, fun])
defp call(:get_and_update, {:field, name}, data, fun), do: remote(Map, :get_and_update!, [data, name, fun])

# The calls down the keys, each with `fn x -> ... end` of the next,
# and `leaf` at the last one.
defp nested(how, data, [key], leaf), do: call(how, key, data, leaf)

defp nested(how, data, [key | rest], leaf) do
  x = {:x, [], Kernel}
  call(how, key, data, fun(x, nested(how, x, rest, leaf)))
end

# The second element of what getting and updating gives.
defp updated(data, keys, leaf), do: remote(:erlang, :element, [2, nested(:get_and_update, data, keys, leaf)])

# `put_in(path, value)`: the data with the value at the path.
defmacro put_in(path, value) do
  {data, keys} = unnest(path, [])

  case kind_of(keys) do
    :field -> nested(:update, data, keys, fun(anything(), value))
    :access -> updated(data, keys, fun(anything(), {nil, value}))
    :mixed -> updated(data, keys, fun(anything(), {nil, value}))
    :none -> unverified({:put_in, :none})
  end
end

# `update_in(path, fun)`: the data with the value at the path updated
# by the function.
defmacro update_in(path, function) do
  {data, keys} = unnest(path, [])
  x = {:x, [], Kernel}

  case kind_of(keys) do
    :field -> nested(:update, data, keys, function)
    :access -> updated(data, keys, fun(x, {nil, {{:., [], [function]}, [], [x]}}))
    :mixed -> updated(data, keys, fun(x, {nil, {{:., [], [function]}, [], [x]}}))
    :none -> unverified({:update_in, :none})
  end
end

# Return both the value reported by the callback and the updated data.
defmacro get_and_update_in(path, function) do
  case unnest(path, []) do
    {_, []} -> unverified({:get_and_update_in, :none})
    {data, keys} -> nested(:get_and_update, data, keys, function)
  end
end

# Reading a field short-circuits the rest of the path on nil. Access
# calls, including consecutive ones, pass the result to the next key.
defmacro get_in(path) do
  case unnest(path, []) do
    {_, []} -> :erlang.error(ArgumentError)
    {data, keys} -> fetch_path(data, keys)
  end
end

defp generated_clause(pattern, body), do: {:->, [generated: true], [[pattern], body]}

defp fetch_path(data, []), do: data
defp fetch_path(data, [{:access, key} | rest]) do
  fetch_path(remote(Access, :get, [data, key]), rest)
end

defp fetch_path(data, [{:field, field} | rest]) do
  meta = [generated: true]
  x = {:x, [], Kernel}
  pattern = {:%{}, meta, [{field, x}]}
  badkey = {:{}, meta, [:badkey, field, x]}
  error = {{:., meta, [:erlang, :error]}, meta, [badkey]}
  found = generated_clause(pattern, fetch_path(x, rest))
  clauses = [found, generated_clause(nil, nil), generated_clause(x, error)]
  {:case, meta, [data, [do: clauses]]}
end

# A popped child can remove its parent key through Access. A map
# field must survive, so report a nil result and leave it set to nil.
defmacro pop_in(path) do
  case unnest(path, []) do
    {_, []} -> :erlang.error(ArgumentError)
    {data, keys} -> pop_path(data, keys, {nil, nil})
  end
end

defp pop_path(_, [{:field, _}], _), do: :erlang.error(ArgumentError)

defp pop_path(data, [{:access, key}], missing) do
  meta = [generated: true]
  h = {:h, meta, Kernel}
  pop = {{:., meta, [Access, :pop]}, meta, [h, key]}
  clauses = [generated_clause(nil, missing), generated_clause(h, pop)]
  {:case, meta, [data, [do: clauses]]}
end

defp pop_path(data, [{kind, _} = key | rest], _) do
  x = {:x, [], Kernel}
  missing = case kind do
    :access -> :pop
    :field -> {nil, nil}
  end
  call(:get_and_update, key, data, fun(x, pop_path(x, rest, missing)))
end

# Membership.

# `left in right`: whether `left` is an element of `right`, a list or
# a range, or else an enumerable.
defmacro left in {:.., _, [first, last]} do
  first = Macro.expand(first, __CALLER__)
  last = Macro.expand(last, __CALLER__)
  case {context(__CALLER__), integers?([first, last])} do
    {ctx, true} ->
      in_range(ctx, left, integer(first), integer(last))

    {nil, false} ->
      range_expr = {{:., [], [Range, :new]}, [], [first, last]}
      {{:., [], [Enum, :__in__]}, [], [left, range_expr]}

    _ ->
      unverified({:in, :range, first, last})
  end
end

defmacro left in right do
  membership(context(__CALLER__), left, Macro.expand(right, __CALLER__))
end

defp membership(nil, left, right) when :erlang.is_list(right),
  do: {{:., [], [:lists, :member]}, [], [left, right]}
defp membership(:guard, _, []), do: false
defp membership(:guard, left, [only]), do: {:===, [], [left, only]}

defp membership(:guard, left, [first | rest]) do
  either = fn value, acc -> {:or, [], [acc, {:===, [], [left, value]}]} end
  :lists.foldl(either, {:===, [], [left, first]}, rest)
end

defp membership(nil, left, {{:., _, _}, _, _} = right) do
  {{:., [], [Enum, :__in__]}, [], [left, right]}
end

defp membership(nil, left, {name, _, _} = right)
     when :erlang.is_atom(name) and :erlang."=/="(name, :%) do
  {{:., [], [Enum, :__in__]}, [], [left, right]}
end

defp membership(context, left, {:%{}, _, [__struct__: Range, first: first, last: last, step: step]})
     when :erlang.is_integer(first) and :erlang.is_integer(last) and :erlang.is_integer(step) do
  case {step, :erlang.>(first, last)} do
    {1, false} -> in_range(context, left, first, last)
    {s, true} when :erlang."=:="(s, :erlang.-(1)) -> in_range(context, left, first, last)
    _ -> unverified({:in, context, :stepped_range, first, last, step})
  end
end

defp membership(context, _left, right), do: unverified({:in, context, right})

# Evaluate a call on the left only once outside a guard. A singleton
# range just needs a strict comparison.
defp in_range(_, x, n, n), do: {:===, [], [x, n]}
defp in_range(_, {name, _, context} = x, first, last)
     when :erlang.is_atom(name) and :erlang.is_atom(context) do
  bounds(x, first, last)
end

defp in_range(:guard, x, first, last), do: bounds(x, first, last)
defp in_range(nil, {_, _, _} = expr, first, last) do
  var = {:var, [], Kernel}
  {:__block__, [], [{:=, [], [var, expr]}, bounds(var, first, last)]}
end
defp in_range(_, x, first, last), do: bounds(x, first, last)

defp bounds(x, first, last) do
  generated = [generated: true]
  both = fn left, right -> {{:., [], [Kernel, :and]}, generated, [left, right]} end
  {lower, upper} =
    case :erlang.>(first, last) do
      true -> {:<=, :>=}
      false -> {:>=, :<=}
    end
  tests = both.({lower, [], [x, first]}, {upper, [], [x, last]})
  both.({:is_integer, generated, [x]}, tests)
end

# Ranges.

defmacro (..), do: range(0, :erlang.-(1), 1)

defp range(first, last, step) do
  {:%, [], [Range, {:%{}, [], [first: integer(first), last: integer(last), step: integer(step)]}]}
end

# An integer, or a negated one, `-1`, as its value.
defp integer({:-, _, [value]}) when :erlang.is_integer(value), do: :erlang.-(value)
defp integer(value), do: value

defp integers?(values) do
  :lists.all(fn value -> :erlang.is_integer(integer(value)) end, values)
end

# Expand the operands before deciding whether to build a literal
# struct or leave a Range.new call in the caller's code.
defmacro first..last do
  first = Macro.expand(first, __CALLER__)
  last = Macro.expand(last, __CALLER__)
  case {context(__CALLER__), integers?([first, last])} do
    {nil, true} ->
      case :erlang.>(integer(first), integer(last)) do
        true -> range(first, last, :erlang.-(1))
        false -> range(first, last, 1)
      end
    {nil, false} -> {{:., [], [Range, :new]}, [], [first, last]}
    {:match, _} ->
      {:%, [], [Range, {:%{}, [], [first: integer(first), last: integer(last)]}]}
    other -> unverified({:.., other})
  end
end

# `first..last//step`: the range from `first` to `last`, by `step`.
defmacro first..last//step do
  first = Macro.expand(first, __CALLER__)
  last = Macro.expand(last, __CALLER__)
  step = Macro.expand(step, __CALLER__)
  case {context(__CALLER__), integers?([first, last, step]), integer(step)} do
    {_, _, 0} -> :erlang.error(ArgumentError)
    {nil, true, _} -> range(first, last, step)
    {nil, false, _} -> {{:., [], [Range, :new]}, [], [first, last, step]}
    {:match, _, _} -> range(first, last, step)
    {:guard, _, _} -> range(first, last, step)
    other -> unverified({:"..//", other})
  end
end

# Errors.

# `Module.exception(argument)`.
defp exception(module, argument), do: {{:., [], [module, :exception]}, [], [argument]}

# `:erlang.error(exception, :none, error_info: %{module: Exception})`.
defp raises(exception) do
  error_info = [error_info: {:%{}, [], [module: Exception]}]
  {{:., [], [:erlang, :error]}, [], [exception, :none, error_info]}
end

# `raise message`, a RuntimeError of a string, or `raise Module`, or
# `raise exception` of a variable, which Kernel.Utils makes one of.
defp raised_exception(message, caller) do
  message = Macro.expand(message, caller)
  case {context(caller), message} do
    {nil, text} when :erlang.is_binary(text) -> exception(RuntimeError, text)
    {nil, {:<<>>, _, _}} -> exception(RuntimeError, message)
    {nil, {:<>, _, [_, _]}} -> exception(RuntimeError, message)
    {nil, module} when :erlang.is_atom(module) -> exception(module, [])
    {nil, {:%, _, _}} -> {{:., [], [Kernel.Utils, :raise]}, [], [message]}
    {nil, {name, _, args}} when :erlang.is_atom(name) and :erlang.is_list(args) ->
      {{:., [], [Kernel.Utils, :raise]}, [], [message]}
    {nil, {{:., _, _}, _, args}} when :erlang.is_list(args) ->
      {{:., [], [Kernel.Utils, :raise]}, [], [message]}
    {nil, {name, _, context}} when :erlang.is_atom(name) and :erlang.is_atom(context) ->
      {{:., [], [Kernel.Utils, :raise]}, [], [message]}
    other -> unverified({:raise, other})
  end
end

defmacro raise(message), do: raises(raised_exception(message, __CALLER__))

# A reraised error uses the supplied stack even when it replaces the
# exception. Leave the stack expression intact for the caller to evaluate.
defmacro reraise(message, stack) do
  reason = raised_exception(message, __CALLER__)
  {{:., [], [:erlang, :raise]}, [], [:error, reason, stack]}
end

defmacro reraise(module, attributes, stack) do
  case context(__CALLER__) do
    nil -> {{:., [], [:erlang, :raise]}, [], [:error, exception(module, attributes), stack]}
    other -> unverified({:reraise, other})
  end
end

# `raise Module, attributes`: the module's exception of them.
defmacro raise(module, attributes) do
  case context(__CALLER__) do
    nil -> {{:., [], [:erlang, :error]}, [], [exception(module, attributes)]}
    other -> unverified({:raise, other})
  end
end

# `match?(pattern, expression)`: whether the expression's value matches
# the pattern, its guard included, a case with a generated catch-all.
defmacro match?(pattern, expression) do
  otherwise = {:->, [generated: true], [[{:_, [generated: true], Kernel}], false]}
  {:case, [], [expression, [do: [{:->, [], [[pattern], true]}, otherwise]]]}
end
