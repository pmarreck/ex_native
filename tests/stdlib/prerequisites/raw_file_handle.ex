defmodule NativeRawFileHandleContract do
  def main do
    :ok = File.write("bytes", "ab\ncde")
    {:ok, file} = :file.open("bytes", [:raw, :binary, :read])
    same = file
    IO.inspect(:file.read(file, 2))
    IO.inspect(:file.pread(same, 3, 2))
    IO.inspect(:file.position(file, :cur))
    IO.inspect(:file.position(same, {:eof, -2}))
    IO.inspect(:file.read(file, 100))
    IO.inspect(:file.read(same, 1))
    IO.inspect(:file.write(file, ""))
    IO.inspect(:file.write(file, "!"))
    IO.inspect(:file.close(same))
    IO.inspect(:file.read(file, 0))
    IO.inspect(:file.read(file, 1))
    IO.inspect(:file.close(file))

    {:ok, characters} = :file.open("bytes", [:raw])
    {:ok, [first, second]} = :file.read(characters, 2)
    IO.inspect({first, second})
    :ok = :file.close(characters)

    {:ok, append} = :file.open("bytes", [:raw, :binary, :read, :append])
    IO.inspect(:file.position(append, :bof))
    IO.inspect(:file.write(append, "!"))
    IO.inspect(:file.position(append, :cur))
    IO.inspect(:file.position(append, 0))
    IO.inspect(:file.read(append, 20))
    :ok = :file.close(append)

    case :file.open("bytes", [:raw, :binary, :exclusive]) do
      {:error, reason} -> IO.inspect(reason)
      {:ok, unexpected} -> IO.inspect(:file.close(unexpected))
    end

    case :file.open("absent", [:raw, :binary]) do
      {:error, reason} -> IO.inspect(reason)
      {:ok, unexpected} -> IO.inspect(:file.close(unexpected))
    end

    lines()
    IO.puts("completed")
  end

  defp write_iodata(file, byte), do: :file.write(file, ["!", [byte]])

  defp lines do
    :ok = File.write("lines", "one\r\nrest\rbroken\ntrailing")
    {:ok, file} = :file.open("lines", [:raw, :binary, :read, :write])
    IO.inspect(:file.read_line(file))
    IO.inspect(:file.pread(file, 0, 3))
    IO.inspect(:file.read(file, 1))
    IO.inspect(:file.read_line(file))
    IO.inspect(write_iodata(file, ??))
    IO.inspect(write_iodata(file, 256))
    IO.inspect(:file.position(file, {:cur, -2}))
    IO.inspect(:file.read_line(file))
    IO.inspect(:file.read_line(file))
    :ok = :file.close(file)
    IO.inspect(:file.read_line(file))

    {:ok, characters} = :file.open("lines", [:raw])
    {:ok, [a, b, c, newline]} = :file.read_line(characters)
    IO.inspect({a, b, c, newline})
    :ok = :file.close(characters)

    :ok = File.write("wide", [:binary.copy("x", 8191), "\r\nlast"])
    {:ok, wide} = :file.open("wide", [:raw, :binary])
    {:ok, wide_line} = :file.read_line(wide)
    IO.inspect(byte_size(wide_line))
    IO.inspect(:file.position(wide, :cur))
    IO.inspect(:file.read(wide, 4))
    :ok = :file.close(wide)
  end

  defp attempt(file) do
    reading =
      try do
        :file.read(file, 1)
      rescue
        ErlangError -> :wrong_owner
      end

    writing =
      try do
        write_iodata(file, 256)
      rescue
        ErlangError -> :wrong_owner
      end

    {reading, writing}
  end

  def actor do
    main()
    {:ok, file} = :file.open("bytes", [:raw, :binary])
    parent = self()
    token = make_ref()
    {child, monitor} = spawn_monitor(fn -> send(parent, {token, attempt(file)}) end)

    receive do
      {^token, outcome} -> IO.inspect(outcome)
    end

    receive do
      {:DOWN, ^monitor, :process, ^child, reason} -> IO.inspect(reason)
    end

    IO.inspect(:file.read(file, 1))
    IO.inspect(:file.close(file))
    IO.puts("actor completed")
  end
end
