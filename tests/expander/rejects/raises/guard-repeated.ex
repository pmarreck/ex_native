defmodule BadGuard do
  defguard repeated(x, x) when x > 0
  def run, do: repeated(1, 2)
end
