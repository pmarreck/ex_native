Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.OptionParserArgv do
  @moduledoc false
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  def split(text), do: tokenize(leading_spaces(text), <<>>, [], nil)

  defp tokenize(<<>>, <<>>, results, nil), do: reverse(results, [])
  defp tokenize(<<>>, token, results, nil), do: reverse([token | results], [])
  defp tokenize(<<>>, _, _, quote) when is_integer(quote) do
    message = <<"argv string did not terminate properly, a ", quote, " was opened but never closed">>
    :erlang.error(RuntimeError.exception(message))
  end
  defp tokenize(<<?\\, quote, rest::binary>>, token, results, quote),
    do: tokenize(rest, <<token::binary, quote>>, results, quote)
  defp tokenize(<<quote, rest::binary>>, token, results, nil) when quote == ?" or quote == ?',
    do: tokenize(rest, token, results, quote)
  defp tokenize(<<quote, rest::binary>>, token, results, quote),
    do: tokenize(rest, token, results, nil)
  defp tokenize(<<?\\, byte, rest::binary>>, token, results, nil)
       when byte == ?\s or byte == ?' or byte == ?",
    do: tokenize(rest, <<token::binary, byte>>, results, nil)
  defp tokenize(<<?\s, rest::binary>>, token, results, nil),
    do: tokenize(leading_spaces(rest), <<>>, [token | results], nil)
  defp tokenize(<<byte, rest::binary>>, token, results, quote),
    do: tokenize(rest, <<token::binary, byte>>, results, quote)

  defp leading_spaces(<<?\s, rest::binary>>), do: leading_spaces(rest)
  defp leading_spaces(input), do: input

  def format(entries, options) when is_list(entries),
    do: to_arguments(entries, lookup(options, :switches, []), [])

  def format(enumerable, options) do
    reverse_entries = Enum.reduce_while(enumerable, [], fn entry, entries ->
      {:cont, [entry | entries]}
    end)
    to_arguments(reverse(reverse_entries, []), lookup(options, :switches, []), [])
  end

  defp to_arguments([], _, reversed), do: reverse(reversed, [])
  defp to_arguments([{key, value} | remaining], types, reversed),
    do: to_arguments(remaining, types, reverse(arguments(key, value, types), reversed))

  def switch(key, prefix) when is_atom(key), do: hyphenate(Atom.to_string(key), prefix)

  defp hyphenate(<<>>, output), do: output
  defp hyphenate(<<?_, rest::binary>>, output), do: hyphenate(rest, <<output::binary, ?->>)
  defp hyphenate(<<byte, rest::binary>>, output), do: hyphenate(rest, <<output::binary, byte>>)

  defp arguments(_, nil, _), do: []
  defp arguments(key, true, _), do: [switch(key, "--")]
  defp arguments(key, false, _), do: [switch(key, "--no-")]
  defp arguments(key, value, types) do
    name = switch(key, "--")
    case lookup(types, key, nil) do
      :count -> repeat(name, value, [])
      _ -> [name, String.Chars.to_string(value)]
    end
  end

  defp repeat(_, 0, reversed), do: reversed
  defp repeat(name, count, reversed) when is_integer(count) and count > 0,
    do: repeat(name, count - 1, [name | reversed])

  defp lookup([], _, default), do: default
  defp lookup([{key, value} | _], key, _), do: value
  defp lookup([_ | rest], key, default), do: lookup(rest, key, default)

  defp reverse([], acc), do: acc
  defp reverse([head | rest], acc), do: reverse(rest, [head | acc])
end
