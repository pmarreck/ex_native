defmodule NativeWith do
  def main do
    IO.puts(work(List.first(System.argv(), "ok"), :denied))
    IO.puts(no_else(List.first(System.argv(), "ok")) === :denied)
  end

  def unmatched_else do
    IO.puts("before")

    with :ok <- identity(:bad) do
      "unexpected success"
    else
      :other -> "unexpected else"
    end
  end

  def bad_assignment do
    IO.puts("before")

    with :ok <- identity(:ok),
         {:ok, _value} = identity(:bad) do
      "unexpected success"
    else
      _ -> "unexpected else"
    end
  end

  defp work(argument, fallback) do
    with {:ok, number} <- read(argument),
         IO.puts("after read"),
         {:ok, copied} = wrap(number),
         {:ok, accepted} when accepted > 5 <- inspected(copied) do
      accepted
    else
      ^fallback -> "denied"
      {:ok, _} -> "guard failed"
    end
  end

  defp no_else(argument) do
    with {:ok, number} <- read(argument), do: number
  end

  defp read("ok"), do: {:ok, 7}
  defp read("low"), do: {:ok, 1}
  defp read(_), do: :denied

  defp wrap(value), do: {:ok, value}
  defp identity(value), do: value

  defp inspected(value) do
    IO.puts("after assignment")
    {:ok, value}
  end
end
