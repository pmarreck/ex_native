defmodule NativeWriteFileContract do
  def main do
    IO.inspect(:file.write_file("raw", ["a", [0 | <<255>>]]))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.write_file("raw", ["b"], [:append, :raw]))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.write_file("raw", "missing", [:exclusive]))
    IO.inspect(:file.write_file("raw", "X", [:read]))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.write_file("raw", "sync", [:sync]))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.write_file("new", "created", [:exclusive]))
    IO.inspect(File.read("new"))
    IO.inspect(:file.write_file("raw", "ignored option", [:unknown_mode]))
    IO.inspect(File.read("raw"))

    IO.inspect(:file.write_file("raw", [256]))
    IO.inspect(:file.write_file("raw", [<<7::size(3)>>], [:raw]))
    IO.inspect(:file.write_file("raw", [1 | :invalid], [:raw]))
    IO.inspect(:file.write_file("missing/leaf", [:invalid]))
    IO.inspect(File.read("raw"))
    IO.inspect(:file.write_file("missing/leaf", "good"))
    IO.inspect(:file.write_file("directory", "good", [:raw]))
    IO.inspect(:file.write_file("directory", [:bad], [:raw]))
    IO.inspect(:file.write_file(<<"invalid", 0, "name">>, "good"))

    IO.inspect(File.write(["café/", "data"], [<<"start", 0>>, [1 | <<2>>]]))
    IO.inspect(File.write(["café/", "data"], ["tail"], [:append]))
    IO.inspect(File.read("café/data"))
    IO.inspect(File.write!("café/utf8", <<233>>, [:utf8]))
    IO.inspect(File.read("café/utf8"))
    IO.inspect(File.write("café/raw", <<233>>, [:raw, :utf8]))
    IO.inspect(File.read("café/raw"))
    IO.inspect(File.write!("bang", "done"))
    print_failure(["directory/", "missing"], [:exclusive])
  end

  def bare do
    :ok = :file.write_file("bare", "written")
  end

  defp print_failure(path, modes) do
    IO.inspect(File.write!(path, [:invalid], modes))
  rescue
    error in File.Error ->
      IO.inspect({error.reason, error.path, error.action, Exception.message(error)})
  end
end
