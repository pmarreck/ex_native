defmodule StandaloneScript do
  def main, do: IO.puts("explicit main")
  def text, do: "script body"
end

alias StandaloneScript, as: Local
IO.puts(Local.text())
IO.puts("second statement")
