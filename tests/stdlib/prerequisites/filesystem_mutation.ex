defmodule NativeFilesystemMutationContract do
  def main do
    IO.inspect(:file.make_dir("raw"))
    IO.inspect(:file.make_dir("raw"))
    IO.inspect(:file.del_dir("raw"))
    IO.inspect(:file.del_dir("raw"))
    IO.inspect(:file.delete("data"))
    IO.inspect(:file.delete("data"))
    IO.inspect(:file.make_dir("container/file/child"))
    IO.inspect(:file.del_dir("container"))
    IO.inspect(:file.del_dir("container/file"))
    IO.inspect(:file.delete("container"))
    IO.inspect(:file.make_dir(<<"embedded", 0, "rest">>))
    IO.inspect(:file.del_dir(<<0>>))
    IO.inspect(:file.delete(""))

    IO.inspect(File.mkdir(["café/", [?f, ?i, ?r, ?s, ?t]]))
    IO.inspect(File.mkdir!(["café/", "second"]))
    IO.inspect(File.rmdir(["café/", "first"]))
    IO.inspect(File.rmdir!(["café/", "second"]))
    IO.inspect(File.rm(["container/", "remove"]))
    IO.inspect(File.rm!(["container/", "remove-bang"]))
    mkdir_failure(["container/", "file"])
    rmdir_failure("container")
    rm_failure(["container/", "missing"])

    case :os.type() do
      {:unix, _} -> symlinks()
      {:win32, _} -> readonly_file()
    end
  end

  def bare do
    :ok = :file.make_dir("bare")
  end

  defp symlinks do
    IO.inspect(:file.del_dir("link"))
    IO.inspect(:file.delete("link"))
    IO.inspect(:file.delete("dangling"))
  end

  defp readonly_file do
    IO.inspect(:file.delete("readonly"))
    IO.inspect(File.rm("readonly"))
  end

  defp mkdir_failure(path) do
    IO.inspect(File.mkdir!(path))
  rescue
    error in File.Error -> print_error(error)
  end

  defp rmdir_failure(path) do
    IO.inspect(File.rmdir!(path))
  rescue
    error in File.Error -> print_error(error)
  end

  defp rm_failure(path) do
    IO.inspect(File.rm!(path))
  rescue
    error in File.Error -> print_error(error)
  end

  defp print_error(error) do
    IO.inspect({error.reason, error.path, error.action, Exception.message(error)})
  end
end
