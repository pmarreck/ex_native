defmodule StandaloneEntry do
  def main, do: IO.puts("main")
  def run, do: IO.puts("run")
end

StandaloneEntry.run()
