defmodule NativeSpecialNames do
  def main do
    with = labeled("with")
    for = labeled("for")
    case = labeled("case")
    cond = labeled("cond")
    receive = labeled("receive")
    try = labeled("try")
    super = labeled("super")

    IO.puts(Enum.join([with, for, case, cond, receive, try, super], ","))
    IO.puts(joined(with, for))
    {:ok, try} = {:ok, "matched"}
    IO.puts(try)
    combine = fn case, cond -> case <> "+" <> cond end
    IO.puts(combine.(case, cond))
  end

  defp joined(with, for), do: for <> "/" <> with

  defp labeled(name) do
    name <> "!"
  end
end
