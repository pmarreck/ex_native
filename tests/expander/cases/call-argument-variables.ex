# A variable defined inside a call's arguments is readable after the call,
# not by the call's next argument; the expander's versions show which.
defmodule ExpanderCase.CallArgumentVariables do
  def remote do
    IO.inspect(x = 1)
    x + 1
  end

  # The second argument, not a literal, is expanded without the first's
  # variables, which the call then makes readable.
  def remote_two(n) do
    :erlang.max(m = 1, n)
    m
  end

  def local do
    pair(a = 1, b = 2)
    {a, b}
  end

  def list do
    [y = 2, 3]
    y
  end

  def tuple do
    {z = 3, 4}
    z
  end

  def rebinding(v) do
    v = v + 1
    pair(v = v * 2, v)
    v
  end

  defp pair(left, right), do: {left, right}
end
