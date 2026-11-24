defmodule NativeCaptures do
  def main do
    callback = &decorate/1
    IO.puts(callback === &decorate/1)
    IO.puts(callback === &other/1)
    IO.puts(invoke(callback, "passed"))
    IO.puts(invoke(callback, 7))
    IO.puts(selected().(observed("argument")))
    printer = &IO.puts/1
    printer.("remote")
    anonymous()
  end

  defp invoke(callback, value), do: callback.(value)
  defp decorate(value), do: value
  defp other(value), do: value

  defp selected do
    IO.puts("receiver")
    &decorate/1
  end

  defp observed(value) do
    IO.puts(value)
    value
  end

  defp anonymous do
    prefix = "initial"
    expected = "value"

    decode = fn
      {:tag, ^expected} -> {prefix, "pinned"}
      {:tag, text} when is_binary(text) -> {prefix, text}
      _ -> {prefix, :wrong}
    end

    prefix = "later"
    arg = List.first(System.argv(), "value")
    term = if arg === "wrong", do: {:tag, 42}, else: {:tag, arg}
    {saved, decoded} = decode.(term)
    IO.puts(is_function(decode))
    IO.puts(saved)
    IO.puts(decoded)

    make = fn outer -> fn inner -> {outer, inner} end end
    nested = make.("outer")
    IO.puts(nested === make.("outer"))
    IO.puts(nested === make.("different"))
    {outer, inner} = nested.("inner")
    IO.puts(outer)
    IO.puts(inner)

    shorthand = &{prefix, &1}
    {visible, data} = shorthand.("shorthand")
    IO.puts(visible)
    IO.puts(data)

    left = if arg === "plain", do: 1.0, else: 1
    right = if arg === "plain", do: 1, else: 1.0
    first = constant(left)
    second = constant(right)
    IO.puts(first == second)
    IO.puts(first === second)

    case selected_callback(arg, prefix).(observed("selected")) do
      {left, right} -> IO.puts(left); IO.puts(right)
      output when is_binary(output) -> IO.puts(output)
    end
  end

  defp constant(value), do: fn -> value end

  defp selected_callback(selection, prefix) do
    IO.puts("choose")
    if selection === "wrong", do: fn value -> {prefix, value} end, else: &decorate/1
  end
end
