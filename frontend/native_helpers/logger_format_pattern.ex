defmodule ExNative.Native.LoggerFormatPattern do
  @moduledoc false

  def parse(nil), do: ["\n", :time, " ", :metadata, "[", :level, "] ", :message, "\n"]

  def parse({module, name} = callback)
      when :erlang.andalso(is_atom(module), is_atom(name)),
      do: callback

  def parse(text) when is_binary(text), do: scan(text, text, 0, [])

  @spec scan(binary(), binary(), integer(), [binary() | atom()]) :: [binary() | atom()]
  defp scan(source, <<?$, first, rest::binary>>, skipped, reversed)
       when :erlang.andalso(first >= ?a, first <= ?z) do
    {suffix, size} = consume_identifier(rest, 1)
    # Keep unmatched bytes between placeholders as a single binary.
    pending = literal(binary_part(source, 0, skipped), reversed)
    word = binary_part(source, skipped + 1, size)
    scan(suffix, suffix, 0, [token(word) | pending])
  end

  defp scan(source, <<_byte, rest::binary>>, skipped, reversed),
    do: scan(source, rest, skipped + 1, reversed)

  defp scan(source, <<>>, _skipped, reversed),
    do: :lists.reverse(literal(source, reversed))

  defp consume_identifier(<<next, rest::binary>>, size)
       when :erlang.andalso(next >= ?a, next <= ?z),
       do: consume_identifier(rest, size + 1)

  defp consume_identifier(suffix, size), do: {suffix, size}

  defp literal(<<>>, reversed), do: reversed
  defp literal(<<?$, word::binary>>, reversed), do: [token(word) | reversed]
  defp literal(text, reversed), do: [text | reversed]

  for name <- [:time, :date, :message, :level, :node, :metadata, :levelpad] do
    defp token(unquote(Atom.to_string(name))), do: unquote(name)
  end

  defp token(word) do
    name = Atom.to_string(String.to_atom(word))
    message = <<?$, name::binary, " is an invalid format pattern">>
    :erlang.error(%ArgumentError{message: message})
  end
end
