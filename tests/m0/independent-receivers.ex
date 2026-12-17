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
  end

  defp forward(receiver, ordinary), do: Independent.Forward.send_to(ordinary, receiver)
end
