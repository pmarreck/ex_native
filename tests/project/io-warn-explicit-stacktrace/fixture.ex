defmodule NativeWarningText do
  def main do
    :ok = IO.warn("plain warning", [])
    :ok = IO.warn([?é, " and text"], [])
    :ok = IO.warn(:message, [])
    :ok = IO.warn(13, [])
    :ok = IO.warn("two\nlines", [
      {Enum, :map, 2, [file: [?s, ?r, ?c, ?., ?e, ?x], line: 18]},
      {NativeWarningText, :main, 0, []}
    ])
    :ok = Application.put_env(:elixir, :ansi_enabled, true)
    :ok = IO.warn("colored", [])
    :ok = Application.put_env(:elixir, :ansi_enabled, false)
    IO.puts("completed")
  end
end
