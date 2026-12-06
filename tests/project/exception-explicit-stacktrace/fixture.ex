defmodule NativeExplicitStacktrace do
  def main do
    file = [?s, ?r, ?c, ?., ?e, ?x]
    location = [file: file, line: 14, column: 9]

    IO.puts(Exception.format_stacktrace_entry({:erlang, :error, 1, location}))
    IO.puts(Exception.format_stacktrace_entry({:lists, :reverse, 1, location}))
    IO.puts(Exception.format_stacktrace_entry({Enum, :map, 2, location}))
    IO.puts(Exception.format_stacktrace_entry({NativeExplicitStacktrace, :run, 2, location}))
    IO.puts(Exception.format_stacktrace_entry({NativeExplicitStacktrace, :__MODULE__, 0, [file: file, line: 10]}))
    IO.puts(Exception.format_stacktrace_entry({NativeExplicitStacktrace, :__MODULE__, 1, [file: file, line: 11]}))
    IO.puts(Exception.format_stacktrace_entry({NativeExplicitStacktrace, :__FILE__, 1, [file: file]}))
    IO.puts(Exception.format_stacktrace_entry({&Enum.count/1, 1, location}))
    IO.puts(Exception.format_fa(&Enum.count/1, [[1, 2], :extra]))
    IO.inspect(Exception.format_stacktrace([{NativeExplicitStacktrace, :run, [1, "value"], []}, {Enum, :map, 2, []}]))
    IO.inspect(Exception.format_stacktrace([]))
    IO.puts("completed")
  end
end
