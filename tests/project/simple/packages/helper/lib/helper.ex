defmodule ProjectDependency do
  defmacro offset(value), do: quote(do: unquote(value) + 7)
  def twice(value), do: ProjectUtility.twice(value)
  def main, do: IO.puts("dependency main must never run")
  def unsupported, do: System.cmd("unused", [])
end
