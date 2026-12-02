Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.OptionParser do
  @moduledoc false
  alias ExNative.Native.{OptionParserArgv, OptionParserErrors}
  @compile {:no_warn_undefined, OptionParserArgv}
  @compile {:no_warn_undefined, OptionParserErrors}
  import Kernel, except: [if: 2, and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2, or: 2]

  def parse(argv), do: parse(argv, [])
  def parse(argv, options) when is_list(argv) and is_list(options),
    do: scan(argv, config(options), false, [], [], [])

  def parse_head(argv), do: parse_head(argv, [])
  def parse_head(argv, options) when is_list(argv) and is_list(options),
    do: scan(argv, config(options), true, [], [], [])

  def parse!(argv), do: parse!(argv, [])
  def parse!(argv, options) when is_list(argv) and is_list(options),
    do: checked(parse(argv, options), options)

  def parse_head!(argv), do: parse_head!(argv, [])
  def parse_head!(argv, options) when is_list(argv) and is_list(options),
    do: checked(parse_head(argv, options), options)

  def next(argv), do: next(argv, [])
  def next(argv, options) when is_list(argv) and is_list(options), do: step(argv, config(options))

  def to_argv(enumerable), do: to_argv(enumerable, [])
  def to_argv(enumerable, options), do: OptionParserArgv.format(enumerable, options)
  def split(text) when is_binary(text), do: OptionParserArgv.split(text)

  defp checked({options, arguments, []}, _), do: {options, arguments}
  defp checked({_, _, errors}, options), do: OptionParserErrors.raise_errors(errors, options)

  defp config(options) do
    strict = lookup(options, :strict, nil)
    switches = lookup(options, :switches, nil)
    {declared, restricted} = case {strict, switches} do
      {nil, nil} ->
        IO.puts(:stderr, "warning: not passing the :switches or :strict option to OptionParser is deprecated")
        {[], false}
      {nil, switches} -> {switches, false}
      {strict, nil} -> {strict, true}
      _ -> invalid_arguments(":switches and :strict cannot be given together")
    end
    declarations = parse_declarations(declared, [])
    {declarations, lookup(options, :aliases, []), restricted,
     lookup(options, :allow_nonexistent_atoms, false), lookup(options, :return_separator, false)}
  end

  defp parse_declarations([], acc), do: reverse(acc, [])
  defp parse_declarations([{name, kinds} | rest], acc) do
    kinds = if is_list(kinds), do: kinds, else: [kinds]
    case unknown_kinds(kinds, <<>>) do
      <<>> ->
        type = default_type(kinds)
        parse_declarations(rest, [{name, {type, has_kind?(kinds, :keep)}} | acc])
      invalid -> invalid_arguments(<<"invalid switch types/modifiers: ", invalid::binary>>)
    end
  end

  defp unknown_kinds([], output), do: output
  defp unknown_kinds([kind | rest], output) do
    if valid_kind?(kind) do
      unknown_kinds(rest, output)
    else
      separator = if output == <<>>, do: <<>>, else: ", "
      unknown_kinds(rest, <<output::binary, separator::binary, inspect(kind)::binary>>)
    end
  end

  defp valid_kind?(:boolean), do: true
  defp valid_kind?(:count), do: true
  defp valid_kind?(:keep), do: true
  defp valid_kind?(:integer), do: true
  defp valid_kind?(:float), do: true
  defp valid_kind?(:string), do: true
  defp valid_kind?(:regex), do: true
  defp valid_kind?(_), do: false

  defp default_type(kinds) do
    case {has_kind?(kinds, :boolean), has_kind?(kinds, :count), has_kind?(kinds, :integer),
          has_kind?(kinds, :float), has_kind?(kinds, :regex), kinds == []} do
      {true, _, _, _, _, _} -> :boolean
      {_, true, _, _, _, _} -> :count
      {_, _, true, _, _, _} -> :integer
      {_, _, _, true, _, _} -> :float
      {_, _, _, _, true, _} -> :regex
      {_, _, _, _, _, true} -> :inferred
      _ -> :string
    end
  end

  defp has_kind?([], _), do: false
  defp has_kind?([kind | _], kind), do: true
  defp has_kind?([_ | rest], kind), do: has_kind?(rest, kind)

  defp invalid_arguments(message), do: :erlang.error(ArgumentError.exception(message))

  defp scan([], _, _, options, arguments, errors), do: result(options, arguments, [], errors)
  defp scan(["--" | tail] = argv, {_, _, _, _, keep}, _, options, arguments, errors) do
    result(options, arguments, if(keep, do: argv, else: tail), errors)
  end
  defp scan([head | tail] = argv, {declarations, _, strict, _, _} = config, only_head, options, arguments, errors) do
    case step(argv, config) do
      {:ok, key, value, continue} ->
        updated = store(key, value, lookup(declarations, key, {:inferred, false}), options)
        scan(continue, config, only_head, updated, arguments, errors)
      {:error, _} ->
        if only_head do
          result(options, arguments, argv, errors)
        else
          scan(tail, config, only_head, options, [head | arguments], errors)
        end
      {:undefined, name, _, continue} ->
        errors = if strict, do: [{name, nil} | errors], else: errors
        scan(continue, config, only_head, options, arguments, errors)
      {:invalid, name, value, continue} ->
        scan(continue, config, only_head, options, arguments, [{name, value} | errors])
    end
  end

  defp result(options, reversed_arguments, tail, errors),
    do: {reverse(options, []), reverse(reversed_arguments, tail), reverse(errors, [])}

  defp store(key, value, {:count, _}, options), do: increment(options, key, value)
  defp store(key, value, {_, true}, options), do: [{key, value} | options]
  defp store(key, value, {_, false}, options), do: [{key, value} | without(options, key, [])]

  defp increment([], key, value), do: [{key, value}]
  defp increment([{key, old} | rest], key, _) when is_integer(old), do: [{key, old + 1} | rest]
  defp increment([head | rest], key, value), do: [head | increment(rest, key, value)]

  defp without([], _, acc), do: reverse(acc, [])
  defp without([{key, _} | tail], key, acc), do: without(tail, key, acc)
  defp without([head | rest], key, acc), do: without(rest, key, [head | acc])

  defp step(["--" | _] = argv, _), do: {:error, argv}
  defp step(["-" | _] = argv, _), do: {:error, argv}
  defp step([<<"- ", _::binary>> | _] = argv, _), do: {:error, argv}
  defp step([<<"--", argument::binary>> | rest], config) do
    {name, value} = assignment(argument, <<>>)
    label = <<"--", name::binary>>
    case contains?(name, ?_) do
      true -> {:undefined, label, value, rest}
      false -> long(name, label, value, rest, config)
    end
  end
  defp step([<<?-, argument::binary>> | rest] = argv, config) do
    {name, value} = assignment(argument, <<>>)
    case {value == nil and starts_digit?(name), contains?(name, ?_) or contains?(name, ?-)} do
      {true, _} -> {:error, argv}
      {_, true} -> {:undefined, <<?-, name::binary>>, value, rest}
      _ -> short(name, value, rest, config)
    end
  end
  defp step(argv, _), do: {:error, argv}

  defp long(<<"no-", name::binary>> = whole, label, value, rest, {declarations, _, _, allow, _} = config) do
    key = named_key(name, declarations, allow)
    case {lookup(declarations, key, nil), value} do
      {{:boolean, _}, nil} -> {:ok, key, false, rest}
      {{:boolean, _}, _} -> {:invalid, label, value, rest}
      _ -> tagged(named_key(whole, declarations, allow), label, value, rest, config)
    end
  end
  defp long(name, label, value, rest, {declarations, _, _, allow, _} = config),
    do: tagged(named_key(name, declarations, allow), label, value, rest, config)

  defp short(name, value, rest, {_, aliases, _, allow, _} = config) do
    case String.next_grapheme(name) do
      {letter, <<>>} ->
        key = lookup(aliases, named_key(letter, aliases, allow), nil)
        tagged(key, <<?-, letter::binary>>, value, rest, config)
      {letter, tail} ->
        key = named_key(name, aliases, allow)
        case lookup(aliases, key, nil) do
          nil ->
            if starts_digit?(name) do
              empty_short_option()
            else
              short_letters(letter, tail, value, rest, config)
            end
          option ->
            IO.puts(:stderr, <<"warning: multi-letter aliases are deprecated, got: ", inspect(key)::binary>>)
            tagged(option, <<?-, name::binary>>, value, rest, config)
        end
      nil -> empty_short_option()
    end
  end

  defp empty_short_option do
    invalid_arguments("construction of binary failed: segment 1 of type 'binary': expected a binary but got: nil")
  end

  defp short_letters(letter, tail, value, rest, {_, aliases, _, allow, _} = config) do
    key = lookup(aliases, named_key(letter, aliases, allow), nil)
    label = <<?-, letter::binary>>
    case starts_digit?(tail) do
      true -> tagged(key, label, attached(tail, value), rest, config)
      false -> tagged(key, label, nil, expand_short_tail(tail, value, rest, []), config)
    end
  end

  @spec expand_short_tail(binary(), binary() | atom(), [binary()], [binary()]) :: [binary()]
  defp expand_short_tail(input, value, rest, reversed) do
    {letter, tail} = String.next_grapheme(input)
    label = <<?-, letter::binary>>
    case {tail, starts_digit?(tail)} do
      {<<>>, _} -> reverse(reversed, [attached(label, value) | rest])
      {_, true} -> reverse(reversed, [attached(label, attached(tail, value)) | rest])
      _ -> expand_short_tail(tail, value, rest, [label | reversed])
    end
  end

  defp attached(text, nil), do: text
  defp attached(text, value), do: <<text::binary, ?=, value::binary>>

  defp named_key(text, options, allow) do
    name = rewrite(text, ?-, ?_, <<>>)
    case declared_key(name, options) do
      nil -> as_atom(name, allow)
      key -> key
    end
  end

  defp declared_key(_, []), do: nil
  defp declared_key(name, [{key, _} | rest]) do
    if Atom.to_string(key) == name, do: key, else: declared_key(name, rest)
  end

  defp as_atom(name, true), do: List.to_atom(codepoints(name))
  defp as_atom(name, _) do
    List.to_existing_atom(codepoints(name))
  rescue
    ArgumentError -> nil
  end

  defp codepoints(<<>>), do: []
  defp codepoints(<<head::utf8, rest::binary>>), do: [head | codepoints(rest)]

  defp tagged(nil, label, value, rest, _) do
    {actual, rest} = option_value(value, :inferred, rest)
    {:undefined, label, actual, rest}
  end
  defp tagged(key, label, value, rest, {declarations, _, strict, _, _}) do
    case {lookup(declarations, key, nil), strict} do
      {nil, true} -> {:undefined, label, value, rest}
      {nil, _} -> classified(key, label, value, rest, :inferred)
      {{type, _}, _} -> classified(key, label, value, rest, type)
    end
  end

  defp classified(key, label, value, rest, type) do
    {actual, remaining} = option_value(value, type, rest)
    case convert(type, actual) do
      {:ok, parsed} -> {:ok, key, parsed, remaining}
      :invalid -> {:invalid, label, actual, remaining}
    end
  end

  defp option_value(nil, :boolean, rest), do: {true, rest}
  defp option_value(nil, :count, rest), do: {nil, rest}
  defp option_value(nil, type, rest) do
    case available_value(rest) do
      true ->
        [actual | remaining] = rest
        {actual, remaining}
      false -> {if(type == :inferred, do: true, else: nil), rest}
    end
  end
  defp option_value(value, _, rest), do: {value, rest}

  defp available_value([]), do: false
  defp available_value(["-" | _]), do: true
  defp available_value([<<"- ", _::binary>> | _]), do: true
  defp available_value([<<?-, rest::binary>> | _]), do: starts_digit?(rest)
  defp available_value(_), do: true

  defp starts_digit?(<<byte, _::binary>>), do: byte >= ?0 and byte <= ?9
  defp starts_digit?(_), do: false

  defp convert(:count, nil), do: {:ok, 1}
  defp convert(:boolean, true), do: {:ok, true}
  defp convert(:boolean, "true"), do: {:ok, true}
  defp convert(:boolean, "false"), do: {:ok, false}
  defp convert(:integer, value) when is_binary(value), do: entire(Integer.parse(value))
  defp convert(:float, value) when is_binary(value), do: entire(Float.parse(value))
  defp convert(:regex, value) when is_binary(value) do
    case Regex.compile(value, "u") do
      {:ok, regex} -> {:ok, regex}
      _ -> :invalid
    end
  end
  defp convert(:string, value) when is_binary(value), do: {:ok, value}
  defp convert(:inferred, value), do: {:ok, value}
  defp convert(_, _), do: :invalid

  defp entire({value, <<>>}), do: {:ok, value}
  defp entire(_), do: :invalid

  defp assignment(<<?=, rest::binary>>, left), do: {left, rest}
  defp assignment(<<byte, rest::binary>>, left), do: assignment(rest, <<left::binary, byte>>)
  defp assignment(<<>>, left), do: {left, nil}

  defp contains?(<<>>, _), do: false
  defp contains?(<<byte, _::binary>>, byte), do: true
  defp contains?(<<_, rest::binary>>, byte), do: contains?(rest, byte)

  defp rewrite(<<>>, _, _, acc), do: acc
  defp rewrite(<<from, rest::binary>>, from, to, acc), do: rewrite(rest, from, to, <<acc::binary, to>>)
  defp rewrite(<<byte, rest::binary>>, from, to, acc), do: rewrite(rest, from, to, <<acc::binary, byte>>)

  defp lookup([], _, default), do: default
  defp lookup([{key, value} | _], key, _), do: value
  defp lookup([_ | rest], key, default), do: lookup(rest, key, default)

  defp reverse([], acc), do: acc
  defp reverse([head | rest], acc), do: reverse(rest, [head | acc])
end
