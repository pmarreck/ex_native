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

  # Membership.

  # `left in right`: whether `left` is an element of `right`, a list or
  # a range, or else an enumerable.
  defmacro left in {:.., _, [first, last]} do
    first = Macro.expand(first, __CALLER__)
    last = Macro.expand(last, __CALLER__)
    case integers?([first, last]) do
      true -> in_range(context(__CALLER__), left, integer(first), integer(last))
      false -> unverified({:in, :range, first, last})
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
  defmacro raise(message) do
    message = Macro.expand(message, __CALLER__)
    case {context(__CALLER__), message} do
      {nil, text} when :erlang.is_binary(text) -> raises(exception(RuntimeError, text))
      {nil, {:<<>>, _, _}} -> raises(exception(RuntimeError, message))
      {nil, {:<>, _, [_, _]}} -> raises(exception(RuntimeError, message))
      {nil, module} when :erlang.is_atom(module) -> raises(exception(module, []))
      {nil, {name, _, context}} when :erlang.is_atom(name) and :erlang.is_atom(context) ->
        raises({{:., [], [Kernel.Utils, :raise]}, [], [message]})
      other -> unverified({:raise, other})
    end
  end

  # `raise Module, attributes`: the module's exception of them.
  defmacro raise(module, attributes) do
    case context(__CALLER__) do
      nil -> {{:., [], [:erlang, :error]}, [], [exception(module, attributes)]}
      other -> unverified({:raise, other})
    end
  end

  # Sigils. A lowercase sigil reads the escapes of its text, as Elixir's
  # documentation lists them, and keeps its interpolations.

  # The text with its escapes read: `\xHH` a byte, `\uHHHH` and `\u{H...}`
  # a code point in UTF-8, the letters of control characters, and any
  # other character as itself. A line continuation and `\x{...}` stop
  # until a case compares them.
  defp unescape(text), do: unescape(text, <<>>)

  defp unescape(<<>>, acc), do: acc
  defp unescape(<<?\\, ?\n, _::binary>>, _acc), do: unverified({:sigil, :continuation})
  defp unescape(<<?\\, ?x, ?{, _::binary>>, _acc), do: unverified({:sigil, :braced_byte})

  defp unescape(<<?\\, ?x, high, low, rest::binary>> = text, acc) do
    case {hex(high), hex(low)} do
      {nil, _} -> unverified({:sigil, :short_byte, text})
      {_, nil} -> unverified({:sigil, :short_byte, text})
      {h, l} -> unescape(rest, <<acc::binary, :erlang.+(:erlang.*(h, 16), l)>>)
    end
  end

  defp unescape(<<?\\, ?u, ?{, rest::binary>>, acc) do
    {point, rest} = braced_hex(rest, 0, 0)
    unescape(rest, <<acc::binary, point::utf8>>)
  end

  defp unescape(<<?\\, ?u, a, b, c, d, rest::binary>> = text, acc) do
    case :lists.member(nil, [hex(a), hex(b), hex(c), hex(d)]) do
      true -> unverified({:sigil, :short_unicode, text})
      false -> unescape(rest, <<acc::binary, hex_value([a, b, c, d])::utf8>>)
    end
  end

  defp unescape(<<?\\, char::utf8, rest::binary>>, acc) do
    unescape(rest, <<acc::binary, escaped(char)::utf8>>)
  end

  defp unescape(<<byte, rest::binary>>, acc), do: unescape(rest, <<acc::binary, byte>>)

  # The digits of `\u{...}` up to its brace, one to six of them.
  defp braced_hex(<<?}, rest::binary>>, value, count) when :erlang.>(count, 0) do
    {value, rest}
  end

  defp braced_hex(<<digit, rest::binary>>, value, count) when :erlang.<(count, 6) do
    case hex(digit) do
      nil -> unverified({:sigil, :braced_unicode})
      n -> braced_hex(rest, :erlang.+(:erlang.*(value, 16), n), :erlang.+(count, 1))
    end
  end

  defp braced_hex(_, _, _), do: unverified({:sigil, :braced_unicode})

  defp hex_value(digits), do: :lists.foldl(fn digit, acc -> :erlang.+(:erlang.*(acc, 16), hex(digit)) end, 0, digits)

  defp hex(c) when :erlang.>=(c, ?0) and :erlang."=<"(c, ?9), do: :erlang.-(c, ?0)
  defp hex(c) when :erlang.>=(c, ?a) and :erlang."=<"(c, ?f), do: :erlang.-(c, 87)
  defp hex(c) when :erlang.>=(c, ?A) and :erlang."=<"(c, ?F), do: :erlang.-(c, 55)
  defp hex(_), do: nil

  # The character an escaped letter stands for.
  defp escaped(?0), do: 0
  defp escaped(?a), do: 7
  defp escaped(?b), do: 8
  defp escaped(?d), do: 127
  defp escaped(?e), do: 27
  defp escaped(?f), do: 12
  defp escaped(?n), do: 10
  defp escaped(?r), do: 13
  defp escaped(?s), do: 32
  defp escaped(?t), do: 9
  defp escaped(?v), do: 11
  defp escaped(char), do: char

  # The parts of interpolated text: each literal part read, and each
  # interpolation, `expr::binary`, kept.
  defp unescape_parts(parts) do
    :lists.map(
      fn
        part when :erlang.is_binary(part) -> unescape(part)
        part -> part
      end,
      parts
    )
  end

  # The code points of UTF-8 text, which holds no backslash.
  defp codepoints(<<>>), do: []
  defp codepoints(<<point::utf8, rest::binary>>), do: [point | codepoints(rest)]

  # The words of ASCII text, split at its whitespace.
  defp words(text), do: words(text, <<>>, [])
  defp words(<<>>, <<>>, acc), do: :lists.reverse(acc)
  defp words(<<>>, word, acc), do: :lists.reverse([word | acc])

  defp words(<<char::utf8, rest::binary>>, word, acc) do
    case {:lists.member(char, [?\s, ?\t, ?\n, ?\r, ?\f, ?\v]), word} do
      {true, <<>>} -> words(rest, <<>>, acc)
      {true, _} -> words(rest, <<>>, [word | acc])
      {false, _} -> words(rest, <<word::binary, word_char(char)::utf8>>, acc)
    end
  end

  # A character of a word: any but the other characters Unicode counts
  # as white space, which no case has compared yet.
  defp word_char(char) do
    spaces = [0x85, 0xA0, 0x1680, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000]

    case {:lists.member(char, spaces), :erlang.>=(char, 0x2000), :erlang."=<"(char, 0x200A)} do
      {true, _, _} -> unverified({:sigil, :unicode_space, char})
      {_, true, true} -> unverified({:sigil, :unicode_space, char})
      _ -> char
    end
  end

  # A word as the modifier asks: a string, an atom or a charlist.
  defp word(word, []), do: word
  defp word(word, [?s]), do: word
  defp word(word, [?a]), do: :erlang.binary_to_atom(word, :utf8)
  defp word(word, [?c]), do: codepoints(word)

  # `~s(text)`: the text, a string.
  defmacro sigil_s({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: unescape(text)
  defmacro sigil_s({:<<>>, meta, parts}, []), do: {:<<>>, meta, unescape_parts(parts)}

  # `~c"text"`: the text's code points, a charlist.
  defmacro sigil_c({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: codepoints(unescape(text))

  defmacro sigil_c({:<<>>, _, parts}, []) do
    pieces =
      :lists.map(
        fn
          part when :erlang.is_binary(part) -> unescape(part)
          {:"::", _, [expression, {:binary, _, _}]} -> expression
        end,
        parts
      )

    {{:., [], [List, :to_charlist]}, [], [pieces]}
  end

  # `~w(words)`: the text's words, as strings, atoms or charlists.
  defmacro sigil_w({:<<>>, _, [text]}, modifiers) when :erlang.is_binary(text) do
    :lists.map(fn each -> word(each, modifiers) end, words(unescape(text)))
  end

  # With interpolation the split, and any per-word conversion, must
  # happen at runtime. Preserve the location on the input bitstring.
  defmacro sigil_w({:<<>>, meta, parts}, modifiers) do
    text = {:<<>>, meta, unescape_parts(parts)}
    words = {{:., [], [String, :split]}, [], [text]}

    case modifiers do
      [] -> words
      [?s] -> words
      [?a] -> convert_words(words, :to_atom)
      [?c] -> convert_words(words, :to_charlist)
    end
  end

  defp convert_words(words, function) do
    name = {{:., [], [String, function]}, [no_parens: true], []}
    convert = {:&, [], [{:/, [context: Kernel, imports: [{2, Kernel}]], [name, 1]}]}
    {{:., [], [:lists, :map]}, [], [convert, words]}
  end

  # The uppercase sigils take their text as it is written, escapes and
  # all: `~S` a string, `~C` its code points and `~W` its words.
  defmacro sigil_S({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: text
  defmacro sigil_C({:<<>>, _, [text]}, []) when :erlang.is_binary(text), do: codepoints(text)

  defmacro sigil_W({:<<>>, _, [text]}, modifiers) when :erlang.is_binary(text) do
    :lists.map(fn each -> word(each, modifiers) end, words(text))
  end

  # ISO date and time sigils build structs with all fields explicit.
  defmacro sigil_D({:<<>>, _, [text]}, []), do: calendar_literal(Date, text)
  defmacro sigil_T({:<<>>, _, [text]}, []), do: calendar_literal(Time, text)
  defmacro sigil_N({:<<>>, _, [text]}, []), do: calendar_literal(NaiveDateTime, text)
  defmacro sigil_U({:<<>>, _, [text]}, []), do: calendar_literal(DateTime, text)

  defp calendar_literal(module, text) do
    fields = :exnative_calendar.fields(module, text)
    {:%, [], [module, {:%{}, [], fields}]}
  end

  # The parser already handles delimiters. Only lowercase sigils can
  # interpolate, in which case compilation is deferred to runtime.
  defmacro sigil_r({:<<>>, _, [text]}, modifiers) when :erlang.is_binary(text) do
    literal_regex(text, modifiers)
  end

  defmacro sigil_r({:<<>>, meta, parts}, modifiers) do
    {{:., [], [Regex, :compile!]}, [], [{:<<>>, meta, parts}, :erlang.list_to_binary(modifiers)]}
  end

  defmacro sigil_R({:<<>>, _, [text]}, modifiers), do: literal_regex(text, modifiers)

  defp literal_regex(text, modifiers) do
    options = regex_options(modifiers)
    pattern =
      case :exnative_regex.validate(text, options) do
        :ok ->
          # The exchange reads only source and options inside :re.import.
          exported = {:{}, [], [:re_exported_pattern, <<>>, text, [:export | options], <<>>]}
          {{:., [], [:re, :import]}, [], [exported]}

        {version, code} ->
          # With /E the serialized bytes are part of the visible value.
          {:{}, [], [:re_exported_pattern, version, text, options, code]}
      end

    {:%{}, [], [__struct__: Regex, re_pattern: pattern, source: text, opts: options]}
  end

  # The options of a regular expression's modifiers, each modifier's
  # put before the ones of the modifiers it follows.
  defp regex_options(modifiers) do
    :lists.foldl(fn modifier, acc -> :lists.append(regex_option(modifier), acc) end, [], modifiers)
  end

  defp regex_option(?i), do: [:caseless]
  defp regex_option(?x), do: [:extended]
  defp regex_option(?s), do: [:dotall, {:newline, :anycrlf}]
  defp regex_option(?m), do: [:multiline]
  defp regex_option(?u), do: [:unicode, :ucp]
  defp regex_option(?f), do: [:firstline]
  defp regex_option(?U), do: [:ungreedy]
  defp regex_option(?r), do: [:ungreedy]
  defp regex_option(?E), do: [:export]
  defp regex_option(_), do: :erlang.error(Regex.CompileError)

  # `match?(pattern, expression)`: whether the expression's value matches
  # the pattern, its guard included, a case with a generated catch-all.
  defmacro match?(pattern, expression) do
    otherwise = {:->, [generated: true], [[{:_, [generated: true], Kernel}], false]}
    {:case, [], [expression, [do: [{:->, [], [[pattern], true]}, otherwise]]]}
  end
end
