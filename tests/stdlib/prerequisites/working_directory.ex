defmodule NativeWorkingDirectoryContract do
  def cwd_only, do: File.cwd()

  def main do
    IO.inspect(:file.get_cwd())
    print_directory()
  end

  defp print_directory do
    IO.inspect(File.cwd())
  rescue
    error in FunctionClauseError ->
      IO.puts(Exception.message(error))
  end
end
