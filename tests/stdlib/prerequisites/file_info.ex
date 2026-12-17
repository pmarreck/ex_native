defmodule NativeFileInfoContract do
  def main do
    [leaf, broken, dir, leaf_stat, broken_stat, leaf_bang, dir_bang] = System.argv()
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
    check_record(:file.read_link_info("leaf-link"), leaf)
    check_record(:file.read_link_info("broken", time: :posix), broken)
    IO.inspect(:file.read_file_info("broken", time: :posix))
    check_record(:file.read_link_info("dir-link", time: :posix), dir)
    IO.inspect(:file.read_file_info("dir-link", time: :posix))
    IO.inspect(File.stat("leaf"))
    IO.inspect(File.stat(["le", [97, 102]], time: :posix))
    IO.inspect(File.stat!("leaf"))
    IO.inspect(File.stat!("leaf-hard", time: :posix))
    {:ok, link} = File.lstat("leaf-stat")
    IO.inspect({:ok, check_stat(link, leaf_stat)})
    {:ok, dangling} = File.lstat("broken-stat", time: :posix)
    IO.inspect({:ok, check_stat(dangling, broken_stat)})
    IO.inspect(check_stat(File.lstat!("leaf-bang"), leaf_bang))
    IO.inspect(check_stat(File.lstat!("dir-bang", time: :posix), dir_bang))

    {:ok, record} = :file.read_file_info("leaf", time: :posix)
    IO.inspect(File.Stat.to_record(File.Stat.from_record(record)) == record)
    IO.inspect(failure(fn -> File.stat!("missing") end))
    IO.inspect(failure(fn -> File.lstat!("missing", time: :posix) end))
    :ok
  end

  def bare do
    File.stat!("leaf")
  end

  # Verify the mutable field against the filesystem before comparing every
  # other field between the two runtimes.
  defp check_record({:ok, record}, expected) do
    true = inspect(elem(record, 4)) === expected
    IO.inspect({:ok, put_elem(record, 4, :verified)})
  end

  defp check_stat(stat, expected) do
    true = inspect(stat.atime) === expected
    %{stat | atime: :verified}
  end

  defp failure(function) do
    function.()
  rescue
    error in File.Error -> {error.reason, error.action, error.path, Exception.message(error)}
  end
end
