defmodule NativeFileTypeContract do
  def main do
    IO.inspect(:elixir_utils.read_file_type("plain"))
    IO.inspect(:elixir_utils.read_file_type("subdir", [:raw]))
    IO.inspect(:elixir_utils.read_file_type("linked-file", [:raw]))
    IO.inspect(:elixir_utils.read_link_type("linked-file"))
    IO.inspect(:elixir_utils.read_link_type("dangling"))
    IO.inspect(:elixir_utils.read_file_type("dangling"))
    IO.inspect(:elixir_utils.read_file_type(<<"invalid", 0, "name">>))
    IO.inspect(File.regular?("plain"))
    IO.inspect(File.regular?(["café/", [?d, ?a, ?t, ?a]], [:raw]))
    IO.inspect(File.regular?("linked-file"))
    IO.inspect(File.regular?("linked-dir", [:raw]))
    IO.inspect(File.dir?("subdir"))
    IO.inspect(File.dir?(["linked", "-dir"], [:raw]))
    IO.inspect(File.dir?("linked-file"))
    IO.inspect(File.exists?("linked-file"))
    IO.inspect(File.exists?("dangling", [:raw]))
    IO.inspect(File.exists?("absent"))
    IO.inspect(File.exists?("subdir/"))
    IO.inspect(File.exists?("plain/"))
    IO.inspect(File.exists?(<<"invalid", 0, "name">>, [:raw]))

    case :os.type() do
      {:unix, _} ->
        IO.inspect(:elixir_utils.read_file_type("pipe"))
        IO.inspect(File.exists?("pipe"))
        IO.inspect(File.regular?("pipe"))
        IO.inspect(:elixir_utils.read_file_type("/dev/null"))
      {:win32, _} -> :ok
    end
  end
end
