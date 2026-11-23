defmodule M0.Invalid do
  def unreachable(), do: missing_function()
  def main(), do: :ok
end
