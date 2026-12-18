defmodule Implicit do
  use GenServer

  @impl GenServer
  def init(x), do: {:ok, x}

  def main do
    check(self())
    true = Process.register(self(), :test_server)
    check(:test_server)
    true = Process.unregister(:test_server)
    check(self())
  end

  defp check(expected) do
    try do
      handle_call(:unhandled, {self(), make_ref()}, :ready)
    rescue
      error in RuntimeError ->
        true = error.message == "attempted to call GenServer #{inspect(expected)} but no handle_call/3 clause was provided"
        IO.puts("call rejected")
    end

    try do
      handle_cast(:unhandled, :ready)
    rescue
      error in RuntimeError ->
        true = error.message == "attempted to cast GenServer #{inspect(expected)} but no handle_cast/2 clause was provided"
        IO.puts("cast rejected")
    end
  end
end
