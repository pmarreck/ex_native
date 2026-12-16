defmodule ExpanderCase.Generated do
  name = :increment
  offset = 10
  def unquote(name)(x) when is_integer(x), do: x + unquote(offset)
  @base offset * 2
  def base, do: unquote(@base)

  for {op, n} <- [twice: 2, triple: 3] do
    def unquote(op)(x), do: x * unquote(n)
  end

  for i <- 1..4, rem(i, 2) == 1 do
    def odd?(unquote(i)), do: true
  end

  def odd?(_), do: false

  Module.register_attribute(__MODULE__, :seen, accumulate: true)
  for item <- [:one, :two] do
    Module.put_attribute(__MODULE__, :seen, item)
  end
  def items, do: @seen
end
