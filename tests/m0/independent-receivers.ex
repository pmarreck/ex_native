defmodule Independent.First do
  def read(value), do: {"first", value}
end

defmodule Independent.Second do
  def read(value), do: {"second", value}
end

defmodule Independent.Forward do
  def send_to(data, receiver), do: dispatch(receiver, data)
  defp dispatch(target, value), do: target.read(value)
end

defmodule Independent.Receivers do
  alias Independent.{First, Second}

  def main do
    {one, atom} = forward(First, First)
    {two, other} = forward(Second, First)
    IO.puts(one)
    IO.puts(two)
    IO.puts(atom === other)
    IO.puts(atom === :"Elixir.Independent.First")
    IO.puts([name: First] === [name: atom])

    # Both comparisons share one Rust helper. The first pair has disjoint
    # keys, but the second pair may still compare equal.
    left = %{first_key() => 1}
    right = %{second_key() => 1}
    IO.puts(left === right)
    IO.puts(right === %{second_key() => 1})
  end

  defp first_key, do: :first
  defp second_key, do: :second
  defp forward(receiver, ordinary), do: Independent.Forward.send_to(ordinary, receiver)
end
