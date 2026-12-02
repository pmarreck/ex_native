Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.OptionParserErrors do
  @moduledoc false
  alias ExNative.Native.{OptionParserArgv, OptionParserSimilarity}
  @compile {:no_warn_undefined, OptionParserArgv}
  @compile {:no_warn_undefined, OptionParserSimilarity}
  import Kernel, except: [if: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2]

  def raise_errors(errors, options) do
    types = declarations(lookup(options, :switches, nil), options)
    aliases = lookup(options, :aliases, [])
    count = length(errors)
    number = Integer.to_string(count)
    noun = if count == 1, do: "error", else: "errors"
    intro = <<number::binary, ?\s, noun::binary, " found!">>
    message = append_errors(errors, types, aliases, intro)
    message = available_options(types, aliases, message)
    :erlang.error(%OptionParser.ParseError{message: message})
  end

  defp declarations(nil, options), do: lookup(options, :strict, [])
  defp declarations(types, _), do: types

  defp append_errors([], _, _, output), do: output
  defp append_errors([{name, argument} | rest], types, aliases, output) do
    bare = strip_dashes(name)
    normalized = replace(bare, ?-, ?_, <<>>)
    known_alias = find_by_name(aliases, normalized)
    type = case known_alias do
      nil -> find_by_name(types, normalized)
      key -> lookup(types, key, nil)
    end
    description = describe_error(name, argument, type, normalized, types)
    append_errors(rest, types, aliases, <<output::binary, ?\n, description::binary>>)
  end

  defp describe_error(name, nil, nil, normalized, choices),
    do: suggestion(<<name::binary, " : Unknown option">>, closest(choices, normalized, nil, 0.8))

  defp describe_error(name, nil, type, normalized, _choices) do
    dashed = replace(normalized, ?_, ?-, <<>>)
    case strip_dashes(name) == dashed do
      true -> <<name::binary, " : Missing argument of type ", type_name(type)::binary>>
      false -> suggestion(<<name::binary, " : Unknown option">>, dashed)
    end
  end

  defp describe_error(name, argument, :regex, _, _) when is_binary(argument) do
    case Regex.compile(argument, "u") do
      {:error, {cause, position}} ->
        number = Integer.to_string(position)
        reason = List.to_string(cause)
        <<name::binary, " : Invalid regular expression ", inspect(argument)::binary, ": ",
          reason::binary, " at position ", number::binary>>
      _ -> expected_type(name, argument, :regex)
    end
  end
  defp describe_error(name, argument, type, _, _), do: expected_type(name, argument, type)

  defp expected_type(name, argument, type),
    do: <<name::binary, " : Expected type ", type_name(type)::binary, ", got ", inspect(argument)::binary>>

  defp type_name(nil), do: <<>>
  defp type_name([]), do: <<>>
  defp type_name(type) when is_atom(type), do: Atom.to_string(type)
  defp type_name(types) do
    message = <<"cannot convert the given list to a string.\n\n",
      "To be converted to a string, a list must either be empty or only\ncontain the following elements:\n\n",
      "  * strings\n  * integers representing Unicode code points\n",
      "  * a list containing one of these three elements\n\nPlease check the given list or call inspect/1 to get the list representation, got:\n\n",
      inspect(types)::binary, ?\n, ?\n>>
    :erlang.error(ArgumentError.exception(message))
  end

  defp suggestion(message, nil), do: message
  defp suggestion(message, name) when is_binary(name), do: <<message::binary, ". Did you mean --", name::binary, ??>>

  defp closest([], _, best, _), do: best
  defp closest([{key, _} | rest], input, best, score) do
    name = Atom.to_string(key)
    similarity = OptionParserSimilarity.distance(name, input)
    case {similarity > 0.8, similarity >= score} do
      {true, true} -> closest(rest, input, replace(name, ?_, ?-, <<>>), similarity)
      _ -> closest(rest, input, best, score)
    end
  end

  defp available_options([], _, message), do: message
  defp available_options(types, aliases, message) do
    sorted = sort(types, [])
    append_options(sorted, aliases, <<message::binary, "\n\nSupported options:">>)
  end

  defp append_options([], _, output), do: output
  defp append_options([{name, type} | rest], aliases, output) do
    {underlying, keep} = presentation(type)
    option = render_switch(name, underlying)
    option = render_aliases(option, name, aliases)
    line = if keep, do: <<option::binary, " (may be given more than once)">>, else: option
    append_options(rest, aliases, <<output::binary, "\n  ", line::binary>>)
  end

  defp presentation(:keep), do: {:string, true}
  defp presentation(type) when is_atom(type), do: {type, false}
  defp presentation(types), do: option_types(types, nil, false)

  defp option_types([], nil, kept), do: {:string, kept}
  defp option_types([], type, kept), do: {type, kept}
  defp option_types([:keep | rest], type, _), do: option_types(rest, type, true)
  defp option_types([type | rest], nil, kept), do: option_types(rest, type, kept)
  defp option_types([_ | rest], type, kept), do: option_types(rest, type, kept)

  defp render_switch(name, :boolean) do
    plain = OptionParserArgv.switch(name, "--")
    case plain do
      <<"--no-", _::binary>> -> plain
      _ -> <<plain::binary, ", ", OptionParserArgv.switch(name, "--no-")::binary>>
    end
  end
  defp render_switch(name, type) do
    symbol = OptionParserArgv.switch(name, "--")
    label = uppercase(Atom.to_string(type), <<>>)
    <<symbol::binary, ?\s, label::binary>>
  end

  defp uppercase(<<>>, output), do: output
  defp uppercase(<<byte, rest::binary>>, output), do: uppercase(rest, <<output::binary, byte - (?a - ?A)>>)

  defp render_aliases(option, name, aliases) do
    keys = alias_keys(aliases, name, [])
    case sort(keys, []) do
      [] -> option
      [first | rest] ->
        text = alias_text(rest, <<?-, Atom.to_string(first)::binary>>)
        <<option::binary, " (alias: ", text::binary, ?)>>
    end
  end

  defp alias_keys([], _, output), do: output
  defp alias_keys([{key, name} | rest], name, output), do: alias_keys(rest, name, [key | output])
  defp alias_keys([_ | rest], name, output), do: alias_keys(rest, name, output)

  defp alias_text([], output), do: output
  defp alias_text([key | rest], output), do: alias_text(rest, <<output::binary, ", -", Atom.to_string(key)::binary>>)

  defp sort([], ordered), do: ordered
  defp sort([item | rest], ordered), do: sort(rest, insert(item, ordered))

  defp insert(item, []), do: [item]
  defp insert(item, [head | _] = tail) when item <= head, do: [item | tail]
  defp insert(item, [head | tail]), do: [head | insert(item, tail)]

  defp strip_dashes(<<?-, rest::binary>>), do: strip_dashes(rest)
  defp strip_dashes(input), do: input

  defp replace(<<>>, _, _, output), do: output
  defp replace(<<from, rest::binary>>, from, to, output), do: replace(rest, from, to, <<output::binary, to>>)
  defp replace(<<byte, rest::binary>>, from, to, output), do: replace(rest, from, to, <<output::binary, byte>>)

  defp find_by_name([], _), do: nil
  defp find_by_name([{key, value} | rest], name) do
    if Atom.to_string(key) == name, do: value, else: find_by_name(rest, name)
  end

  defp lookup([], _, default), do: default
  defp lookup([{key, value} | _], key, _), do: value
  defp lookup([_ | rest], key, default), do: lookup(rest, key, default)
end
