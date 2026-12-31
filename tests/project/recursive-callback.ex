defmodule RecursiveCallback.Empty do
  defstruct [:field]
end

defmodule RecursiveCallback do
  # The inner reduction can only return a binary as its reason.
  # The outer reduction's initial struct cannot reach interpolation.
  def inner(values) do
    Enum.reduce_while(values, {:ok, "all"}, fn
      :stop, _ -> {:halt, {:error, "stopped"}}
      _, acc -> {:cont, acc}
    end)
  end

  def step(items, _) do
    case inner(items) do
      {:ok, text} -> {:cont, {:ok, text}}
      {:error, reason} -> {:halt, {:error, "invalid: #{reason}"}}
      _ -> raise("unexpected reduction result")
    end
  end

  def outer(groups) do
    Enum.reduce_while(groups, {:error, %RecursiveCallback.Empty{field: :empty}}, &step/2)
  end

  def main do
    IO.inspect(outer([[:yes], [:stop]]))
    IO.inspect(outer([[:yes], [:go]]))
  end
end
