defmodule ExNative.Native.ErlangFormatScan do
  @moduledoc false

  def scan(format, arguments) when is_atom(format),
    do: entries(:erlang.atom_to_list(format), arguments, [])

  def scan(format, arguments) when is_binary(format),
    do: entries(:erlang.binary_to_list(format), arguments, [])

  def scan(format, arguments), do: entries(format, arguments, [])

  defp entries([?~ | rest], arguments, reversed) do
    {width, adjust, rest, arguments} = width(rest, arguments)
    {precision, rest, arguments} = precision(rest, arguments)
    {padding, rest, arguments} = pad(rest, arguments)
    {encoding, strings, order, rest, arguments} =
      options(rest, arguments, :latin1, true, :undefined)

    case rest do
      [control | remaining] ->
        {operands, arguments} = take_arguments(argument_count(control), arguments)
        instruction = %{
          width: width,
          adjust: adjust,
          precision: precision,
          pad_char: padding,
          encoding: encoding,
          strings: strings,
          maps_order: order,
          args: operands,
          control_char: control
        }
        entries(remaining, arguments, [instruction | reversed])

      _ -> bad_format()
    end
  end

  defp entries([literal | rest], arguments, reversed),
    do: entries(rest, arguments, [literal | reversed])

  defp entries([], [], reversed), do: :lists.reverse(reversed)
  defp entries(_format, _arguments, _reversed), do: bad_format()

  defp width([?- | rest], arguments) do
    case number(rest, arguments) do
      {width, rest, arguments} when is_integer(width) -> alignment(-width, rest, arguments)
      _ -> bad_format()
    end
  end

  defp width(format, arguments) do
    {width, rest, arguments} = number(format, arguments)
    alignment(width, rest, arguments)
  end

  defp alignment(width, rest, arguments)
       when :erlang.andalso(is_integer(width), width < 0),
    do: {-width, :left, rest, arguments}

  defp alignment(width, rest, arguments), do: {width, :right, rest, arguments}

  defp precision([?. | rest], arguments), do: number(rest, arguments)
  defp precision(rest, arguments), do: {:none, rest, arguments}

  defp number([?* | rest], [value | arguments]) when is_integer(value), do: {value, rest, arguments}

  defp number([digit | rest], arguments)
       when :erlang.andalso(is_integer(digit), :erlang.andalso(digit >= ?0, digit <= ?9)),
       do: digits(rest, arguments, digit - ?0)

  defp number(rest, arguments), do: {:none, rest, arguments}

  defp digits([digit | rest], arguments, previous)
       when :erlang.andalso(is_integer(digit), :erlang.andalso(digit >= ?0, digit <= ?9)),
       do: digits(rest, arguments, previous * 10 + digit - ?0)

  defp digits(rest, arguments, value), do: {value, rest, arguments}

  defp pad([?., ?* | rest], [padding | arguments]), do: {padding, rest, arguments}
  defp pad([?., padding | rest], arguments), do: {padding, rest, arguments}
  defp pad(rest, arguments), do: {?\s, rest, arguments}

  defp options([?t | rest], arguments, _encoding, strings, order),
    do: options(rest, arguments, :unicode, strings, order)

  defp options([?l | rest], arguments, encoding, _strings, order),
    do: options(rest, arguments, encoding, false, order)

  defp options([?k | rest], arguments, encoding, strings, _order),
    do: options(rest, arguments, encoding, strings, :ordered)

  defp options([?K | rest], [order | arguments], encoding, strings, _order),
    do: options(rest, arguments, encoding, strings, order)

  defp options(rest, arguments, encoding, strings, order),
    do: {encoding, strings, order, rest, arguments}

  for control <- [?w, ?p, ?s, ?e, ?f, ?g, ?b, ?B, ?+, ?#, ?c, ?i],
    do: defp(argument_count(unquote(control)), do: 1)

  for control <- [?W, ?P, ?x, ?X],
    do: defp(argument_count(unquote(control)), do: 2)

  defp argument_count(?~), do: 0
  defp argument_count(?n), do: 0
  defp argument_count(_control), do: bad_format()

  defp take_arguments(0, arguments) when is_list(arguments), do: {[], arguments}
  defp take_arguments(1, [first | rest]), do: {[first], rest}
  defp take_arguments(2, [first, second | rest]), do: {[first, second], rest}
  defp take_arguments(_count, _arguments), do: bad_format()

  defp bad_format, do: :erlang.error(:badarg)
end
