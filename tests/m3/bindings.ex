defmodule NativeBindings do
  def main do
    value = observed()
    {:ok, captured} = wrapped(value)
    ^captured = value
    value = "rebound"

    IO.puts(captured)
    IO.puts(value)
    IO.puts(binding_result(captured) === {:ok, captured})
    IO.puts(observed() |> wrapped() |> elem(1))
  end

  def missing do
    IO.puts("before")
    value = List.first(System.argv(), :bad)
    {:ok, _} = value
  end

  defp binding_result(value), do: {:ok, _} = wrapped(value)
  defp wrapped(value), do: {:ok, value}

  defp observed do
    IO.puts("evaluated")
    "payload"
  end
end
