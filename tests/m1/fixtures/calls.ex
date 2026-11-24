defmodule Bridge do
  def identify(value), do: return_value(value)
  defp return_value(value), do: value
end

defmodule Calls do
  def main, do: IO.puts(Bridge.identify("from a cross-module call"))
end
