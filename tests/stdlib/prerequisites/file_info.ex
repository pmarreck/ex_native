defmodule NativeFileInfoContract do
  def main do
    IO.inspect(:file.read_file_info("leaf"))
    IO.inspect(:file.read_file_info("leaf", time: :posix))
    IO.inspect(:file.read_file_info("leaf", time: :universal))
    IO.inspect(:file.read_file_info("leaf", time: :local))
    IO.inspect(:file.read_file_info("leaf", time: :posix, time: :universal))
    IO.inspect(:file.read_file_info("leaf", time: :bad_time))
    IO.inspect(:file.read_file_info("missing", time: :bad_time))
    IO.inspect(:file.read_file_info("leaf/child", time: :posix))
    IO.inspect(:file.read_file_info("ancient", time: :posix))
    IO.inspect(:file.read_file_info("future", time: :posix))
    IO.inspect(:file.read_file_info("leaf-hard", time: :posix))
    IO.inspect(:file.read_link_info("leaf-link"))
    IO.inspect(:file.read_link_info("broken", time: :posix))
    IO.inspect(:file.read_file_info("broken", time: :posix))
    IO.inspect(:file.read_link_info("dir-link", time: :posix))
    IO.inspect(:file.read_file_info("dir-link", time: :posix))
    IO.inspect(File.stat("leaf"))
    IO.inspect(File.stat(["le", [97, 102]], time: :posix))
    IO.inspect(File.stat!("leaf"))
    IO.inspect(File.stat!("leaf-hard", time: :posix))
    IO.inspect(File.lstat("leaf-link"))
    IO.inspect(File.lstat("broken", time: :posix))
    IO.inspect(File.lstat!("leaf-link"))
    IO.inspect(File.lstat!("dir-link", time: :posix))

    {:ok, record} = :file.read_file_info("leaf", time: :posix)
    IO.inspect(File.Stat.to_record(File.Stat.from_record(record)) == record)
    IO.inspect(failure(fn -> File.stat!("missing") end))
    IO.inspect(failure(fn -> File.lstat!("missing", time: :posix) end))
    :ok
  end

  def bare do
    File.stat!("leaf")
  end

  defp failure(function) do
    function.()
  rescue
    error in File.Error -> {error.reason, error.action, error.path, Exception.message(error)}
  end
end
