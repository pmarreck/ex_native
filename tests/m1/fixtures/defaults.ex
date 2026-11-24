defmodule Defaults do
  @fallback "from a default argument"

  def output(text \\ @fallback), do: IO.puts(text)

  def main do
    output()
    output("from an explicit argument")
  end
end
