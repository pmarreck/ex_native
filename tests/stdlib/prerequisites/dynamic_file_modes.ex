defmodule NativeDynamicFileModes do
  def main do
    :ok = File.write("data", "ab\nc")
    exercise(:raw_binary)
    exercise(:raw_list)
    exercise(:cooked_binary)
    exercise(:cooked_list)
    write("raw-output", [:raw, :write])
    write("cooked-output", [:write])
    :ok = File.write("read_ahead_size", "xx")
    size = byte_size(File.read!("read_ahead_size"))
    observe_read_ahead(buffered_options(:raw_binary, size))
    observe_read_ahead(buffered_options(:raw_list, size))
    observe_read_ahead(buffered_options(:cooked_binary, size))
    observe_read_ahead(buffered_options(:cooked_list, size))
    observe_refill(buffered_options(:raw_binary, size))
    observe_refill(buffered_options(:cooked_binary, size))
    IO.puts("completed")
  end

  defp buffered_options(mode, size), do: [{:read_ahead, size} | options(mode)]

  defp observe_read_ahead(modes) do
    :ok = File.write("read_ahead", "abcdef")
    {:ok, reader} = :file.open("read_ahead", modes)
    {:ok, writer} = :file.open("read_ahead", [:raw, :binary, :write, :read])
    first = :file.read(reader, 1)
    {:ok, 1} = :file.position(writer, 1)
    :ok = :file.write(writer, "ZYG")
    sequential = :file.read(reader, 3)
    IO.inspect({is_pid(reader), first, sequential})
    :ok = :file.close(writer)
    :ok = :file.close(reader)
  end

  defp observe_refill(modes) do
    :ok = File.write("refill", :binary.copy("a", 8208))
    {:ok, reader} = :file.open("refill", modes)
    {:ok, writer} = :file.open("refill", [:raw, :binary, :read, :write])
    {:ok, "a"} = :file.read(reader, 1)
    {:ok, 8194} = :file.position(writer, 8194)
    :ok = :file.write(writer, "b")
    {:ok, consumed} = :file.read(reader, 8192)
    {:ok, 8194} = :file.position(writer, 8194)
    :ok = :file.write(writer, "c")
    retained = :file.read(reader, 4)
    {:ok, 8197} = :file.position(writer, 8197)
    :ok = :file.write(writer, "W")
    cursor = :file.position(reader, :cur)
    refreshed = :file.read(reader, 1)
    IO.inspect({is_pid(reader), byte_size(consumed), retained, cursor, refreshed})
    :ok = :file.close(writer)
    :ok = :file.close(reader)
  end

  defp exercise(mode) do
    {:ok, device} = :file.open("data", options(mode))
    IO.inspect(is_pid(device))
    IO.inspect(:file.position(device, :cur))
    IO.inspect(:file.read(device, 1))
    IO.inspect(:file.read_line(device))
    IO.inspect(:file.pread(device, 0, 1))
    IO.inspect(:file.position(device, {:cur, 0}))
    IO.inspect(:file.close(device))
  end

  defp write(path, modes) do
    {:ok, device} = :file.open(path, modes)
    IO.inspect(:file.write(device, ["ok", [33]]))
    IO.inspect(:file.close(device))
    IO.inspect(File.read(path))
  end

  defp options(:raw_binary), do: [:binary, :raw]
  defp options(:raw_list), do: [:raw, :list, :binary]
  defp options(:cooked_binary), do: [:binary]
  defp options(:cooked_list), do: []
end
