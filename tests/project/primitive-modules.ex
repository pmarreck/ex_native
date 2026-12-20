defmodule :"Elixir.erlang" do
  def is_atom(value), do: {:custom, value}
end

defmodule :Enum do
  def map(xs, f), do: {:raw, f.(xs)}
end

defmodule BuiltinIdentity do
  def run do
    IO.inspect(:"Elixir.erlang".is_atom(:value))
    IO.inspect(:erlang.is_atom(:value))
    IO.inspect({:Enum.map(:a, fn x -> x end), Enum.map([:b], fn x -> x end)})
    a = &:"Elixir.erlang".is_atom/1
    b = &:erlang.is_atom/1
    IO.inspect({a == b, a.(:a), b.(:b)})
    IO.inspect({apply(:"Elixir.erlang", :is_atom, [:a]), apply(:erlang, :is_atom, [:b])})
  end
end
