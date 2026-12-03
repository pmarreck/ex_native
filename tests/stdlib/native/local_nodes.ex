defmodule NativeLocalNodeContract do
  def main do
    IO.inspect({:erlang.is_alive(), Node.alive?(), :erlang.node(), Node.self()})
    IO.inspect({:erlang.nodes(), Node.list()})

    for selector <- [:this, :known, :hidden, :visible, :connected, :not_connected] do
      IO.inspect(nodes(selector))
    end

    IO.inspect(nodes([]))
    IO.inspect(nodes([:visible, :hidden]))
    IO.inspect(nodes([:visible, :this, :known, :this]))
    IO.inspect(nodes([:this, :invalid]))
    IO.inspect(nodes([:known, 3]))
    IO.inspect(nodes([:this | :invalid]))
    IO.inspect(nodes(7))
  end

  defp nodes(selector) do
    {:erlang.nodes(selector), Node.list(selector)}
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
