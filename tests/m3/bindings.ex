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
    nested()
  end

  def missing do
    IO.puts("before")
    value = List.first(System.argv(), :bad)
    {:ok, _} = value
  end

  def nested_failure do
    expected = "match"
    {effect("first"), (^expected = effect("mismatch")), effect("unreached")}
  end

  defp binding_result(value), do: {:ok, _} = wrapped(value)
  defp wrapped(value), do: {:ok, value}

  defp nested do
    value = "old"
    pair = {elem(wrapped(value = effect("new")), 1), value}
    IO.puts(elem(pair, 0))
    IO.puts(elem(pair, 1))
    IO.puts(value)

    {first, second} = {effect("first"), left = (right = effect("second"))}
    IO.puts(first)
    IO.puts(second)
    IO.puts(left)
    IO.puts(right)

    case selected = effect("subject") do
      ^selected -> IO.puts("pinned")
    end
    IO.puts(selected)
  end

  defp effect(value) do
    IO.puts(value)
    value
  end

  defp observed do
    IO.puts("evaluated")
    "payload"
  end
end
