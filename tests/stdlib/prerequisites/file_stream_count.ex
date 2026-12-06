defmodule FileStreamCountContract do
  def main do
    line_boundary = :binary.copy("x", 65_535)
    :ok = File.write("empty", "")
    :ok = File.write("line_boundary", <<line_boundary::binary, "\r\nsecond\nthird">>)
    :ok = File.write("newline", "\n")
    :ok = File.write("ending", "first\nsecond\n")
    :ok = File.write("short", "abcd")
    :ok = File.write("bom", <<239, 187, 191, "0123456789">>)
    :ok = File.write("text", "\uFEFFé\r\n∀\nend")
    :ok = File.write("invalid", <<255>>)

    report(:empty_lines, File.stream!("empty"))
    report(:line_boundary, File.stream!("line_boundary"))
    report(:newline_only, File.stream!("newline"))
    report(:ending_newline, File.stream!("ending"))
    report(:skip_line, File.stream!("ending", [read_offset: 6]))
    report(:skip_all, File.stream!("ending", [read_offset: 99]))
    report(:bytes_empty, File.stream!("empty", 3))
    report(:bytes, File.stream!("short", 3))
    report(:bytes_charlist, File.stream!("short", 3, [:charlist]))
    report(:bom_bytes, File.stream!("bom", 3, [:trim_bom, read_offset: 2]))
    report(:bom_skip_all, File.stream!("bom", 3, [:trim_bom, read_offset: 99]))
    report(:text_lines, File.stream!("text", [:utf8, :trim_bom]))
    report(:text_chunks, File.stream!("text", 2, [:utf8, :trim_bom]))
    file_error(:missing_lines, File.stream!("missing"))
    file_error(:missing_bytes, File.stream!("missing", 2))
    file_error(:invalid_text, File.stream!("invalid", [:utf8]))
    charlist_lines(File.stream!("short", [:charlist]))
    invalid_width()
    IO.puts("completed")
  end

  defp report(label, stream) do
    IO.inspect({label, Enumerable.count(stream), Enum.count(stream)})
  end

  defp file_error(label, stream) do
    IO.inspect({label, Enumerable.count(stream)})
  rescue
    error in File.Error -> IO.inspect({label, error.path, error.reason, error.action})
  end

  defp charlist_lines(stream) do
    IO.inspect({:charlist_lines, Enumerable.count(stream)})
  rescue
    error in CaseClauseError -> IO.inspect({:charlist_lines, :case_clause, error.term})
  end

  defp invalid_width do
    Enumerable.count(File.stream!("short", :invalid_width, []))
  rescue
    error in ArithmeticError -> IO.inspect({:invalid_width, Exception.message(error)})
  end
end
