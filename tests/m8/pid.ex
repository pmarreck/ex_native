defmodule NativeActorPid do
  def main do
    owner = self()
    IO.puts(is_pid(owner))
    IO.puts(owner === self())
    IO.puts(not is_pid(123))
    IO.puts(same(owner, 50))
    IO.puts(wait_for_pid(owner))
  end

  defp same(expected, 0), do: expected === self()
  defp same(expected, n), do: onward(expected, n - 1)
  defp onward(expected, n), do: same(expected, n)

  defp wait_for_pid(owner) do
    result =
      receive do
      after
        1 -> self()
      end

    case result do
      ^owner -> "same actor after suspension"
      _ -> "different actor"
    end
  end
end
