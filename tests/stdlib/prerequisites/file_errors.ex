defmodule NativeFileErrorsContract do
  def main do
    for reason <- [
          :enoent, :eisdir, :enotdir, :eacces, :eperm, :eilseq, :eloop, :einval,
          :enomem, :eio, :eexist, :enotempty, :enotsup, :ebadf, :badarg,
          :terminated, :system_limit, :exnative_unknown
        ] do
      IO.inspect({reason, IO.iodata_to_binary(:file.format_error(reason))})
    end

    IO.inspect(File.read!("fixture/data"))
    IO.inspect(File.read!(["fixture/", [?d, ?a, ?t, ?a]], [:raw]))
    IO.inspect(Enum.sort(File.ls!("fixture")))
    IO.inspect(Enum.sort(File.ls!()))
    read_fail(["fixture/", "missing"])
    list_fail("fixture/data")
    IO.inspect(File.cwd!())
  end

  def cwd_error do
    IO.inspect(File.cwd!())
  rescue
    error in File.Error -> print_error(error)
  end

  defp read_fail(path) do
    IO.inspect(File.read!(path))
  rescue
    error in File.Error -> print_error(error)
  end

  defp list_fail(path) do
    IO.inspect(File.ls!(path))
  rescue
    error in File.Error -> print_error(error)
  end

  defp print_error(error) do
    IO.inspect({error.reason, error.path, Exception.message(error)})
  end
end
