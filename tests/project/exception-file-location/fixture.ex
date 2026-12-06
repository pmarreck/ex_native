defmodule NativeExceptionLocation do
  def main do
    IO.inspect(Exception.format_file_line("foo", 1))
    IO.inspect(Exception.format_file_line("foo", nil))
    IO.inspect(Exception.format_file_line(nil, nil))
    IO.inspect(Exception.format_file_line("α.ex", 0, " "))
    IO.inspect(Exception.format_file_line("α.ex", 0.0, " "))
    IO.inspect(Exception.format_file_line("α.ex", -3, " suffix"))
    IO.inspect(Exception.format_file_line_column("path", 1, 2))
    IO.inspect(Exception.format_file_line_column("path", 1, nil))
    IO.inspect(Exception.format_file_line_column("path", nil, 2))
    IO.inspect(Exception.format_file_line_column("path", 3, 0, " "))
    IO.inspect(Exception.format_file_line_column("path", 3, 0.0, " "))
    IO.inspect(Exception.format_file_line_column([?a, ?b], 3, 4, [?x]))
    IO.inspect(Exception.format_file_line_column(nil, 2, 4, "omitted"))
    IO.puts("completed")
  end

end
