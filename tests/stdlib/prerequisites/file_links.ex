defmodule NativeFileLinksContract do
  def main do
    IO.inspect(:file.make_link("source", "raw-hard"))
    IO.inspect(:file.make_link("source", "raw-hard"))
    IO.inspect(:file.make_link("missing", "raw-new"))
    IO.inspect(File.ln(["café/", "data"], "public-hard"))
    IO.inspect(File.ln!("source", "bang-hard"))
    IO.inspect(File.read("raw-hard"))
    IO.inspect(File.read("public-hard"))
    IO.inspect(File.read("bang-hard"))

    IO.inspect(:file.make_symlink("source", "raw-symbolic"))
    IO.inspect(:file.make_symlink("source", "raw-symbolic"))
    IO.inspect(File.ln_s(["café/", "data"], "public-symbolic"))
    IO.inspect(File.ln_s!("source", "bang-symbolic"))
    IO.inspect(File.ln_s!("missing", "dangling"))
    {:ok, target} = :file.read_link("raw-symbolic")
    IO.inspect(List.to_string(target) === expected("source"))
    IO.inspect(File.read_link(["public-", "symbolic"]) === {:ok, expected("café/data")})
    IO.inspect(File.read_link!("bang-symbolic") === expected("source"))
    IO.inspect(File.read_link("dangling"))
    IO.inspect(:file.read_link("source"))
    IO.inspect(:file.read_link("missing"))
    IO.inspect(:file.read_link(<<"embedded", 0, "rest">>))
    read_failure("source")
    hard_failure("missing", "new")
    symbolic_failure("source", "bang-symbolic")
  end

  def bare do
    :ok = :file.make_link("source", "bare")
  end

  defp expected(target) do
    case :os.type() do
      {:unix, _} -> target
      {:win32, _} ->
        case File.cwd!() do
          path when is_binary(path) -> Path.join(path, target)
        end
    end
  end

  defp read_failure(path) do
    IO.inspect(File.read_link!(path))
  rescue
    error in File.Error ->
      IO.inspect({error.reason, error.action, error.path, Exception.message(error)})
  end

  defp hard_failure(existing, new) do
    IO.inspect(File.ln!(existing, new))
  rescue
    error in File.LinkError -> print_link_error(error)
  end

  defp symbolic_failure(existing, new) do
    IO.inspect(File.ln_s!(existing, new))
  rescue
    error in File.LinkError -> print_link_error(error)
  end

  defp print_link_error(error) do
    IO.inspect({error.reason, error.action, error.existing, error.new, Exception.message(error)})
  end
end
