defmodule NativeDynamicFileModes do
  def main do
    :ok = File.write("data", "ab\nc")
    exercise(:raw_binary)
    exercise(:raw_list)
    exercise(:cooked_binary)
    exercise(:cooked_list)
    write("raw-output", [:raw, :write])
    write("cooked-output", [:write])
    IO.puts("completed")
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
