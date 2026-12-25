defmodule ExpanderCase.Generated do
  name = :increment
  offset = 10
  def unquote(name)(x) when is_integer(x), do: x + unquote(offset)
  @base offset * 2
  def base, do: unquote(@base)

  for {op, n} <- [twice: 2, triple: 3] do
    def unquote(op)(x), do: x * unquote(n)
    def unquote(op)(x, y), do: x * unquote(n) + y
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

  [:one, :two, :unused]
  |> Enum.zip(1..2)
  |> Enum.each(fn {label, limit} ->
    def bucket(n) when n <= unquote(limit), do: unquote(label)
  end)

  def bucket(_), do: :other

  # Phoenix.Template returns a name and path after generating the function.
  for {path, key, content} <- [{"a.html", :first, 1}, {"b.html", :second, 2}] do
    @external_resource path
    @file path
    def unquote(key)(), do: unquote(content)
    {key, path}
  end
  @external_resource "a.html"

  @file {"template.html", 12}
  def from_template, do: :template
  def from_module, do: :module

  for {path, key} <- [{"c.html", :third}, {"d.html", :fourth}] do
    @file path
    def unquote(key)(), do: :ok
  end
end
