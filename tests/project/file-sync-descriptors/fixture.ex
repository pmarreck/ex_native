defmodule NativeFileSyncDescriptors do
  def raw do
    {:ok, writer} = :file.open("raw-file", [:raw, :binary, :read, :write])
    :ok = :file.write(writer, "one\n")
    IO.inspect({:write_data, :file.datasync(writer), File.read!("raw-file")})
    :ok = :file.write(writer, "two\n")
    IO.inspect({:write_all, :file.sync(writer), File.read!("raw-file")})
    :ok = :file.close(writer)
    IO.inspect({:raw_closed, :file.sync(writer), :file.datasync(writer)})

    {:ok, reader} = :file.open("raw-file", [:raw, :binary, :read])
    IO.inspect(:file.read_line(reader))
    IO.inspect({:read_sync, :file.sync(reader), :file.datasync(reader), :file.position(reader, :cur)})
    IO.inspect(:file.read_line(reader))
    :ok = :file.close(reader)
    IO.inspect({:invalid_arguments, :file.sync(:standard_io), :file.datasync(42)})
    IO.puts("raw completed")
  end

  def actor do
    {:ok, dev} = :file.open("cooked-file", [:binary, :read, :write])
    :ok = :file.write(dev, "one\n")
    parent = self()
    {child, child_monitor} = spawn_monitor(fn ->
      send(parent, {:other_sync, :file.datasync(dev)})
    end)

    receive do
      {:other_sync, result} -> IO.inspect({:other_sync, result, File.read!("cooked-file")})
      {:DOWN, ^child_monitor, :process, ^child, reason} -> :erlang.error({:sync_peer_failed, reason})
    end

    receive do
      {:DOWN, ^child_monitor, :process, ^child, :normal} -> :ok
      {:DOWN, ^child_monitor, :process, ^child, reason} -> :erlang.error({:sync_peer_failed, reason})
    end

    :ok = :file.write(dev, "two\n")
    IO.inspect({:cooked, :file.sync(dev), File.read!("cooked-file")})
    monitor = Process.monitor(dev)
    :ok = :file.close(dev)

    receive do
      {:DOWN, ^monitor, :process, ^dev, :normal} -> :ok
    end

    IO.inspect({:cooked_closed, :file.sync(dev), :file.datasync(dev)})
    raw_ownership()
    IO.puts("actor completed")
  end

  defp raw_ownership do
    {:ok, raw} = :file.open("cooked-file", [:raw, :binary, :read])
    parent = self()

    {child, monitor} = spawn_monitor(fn ->
      send(parent, {:wrong_owner, try_raw_sync(raw), try_raw_datasync(raw)})
    end)

    receive do
      {:wrong_owner, sync, datasync} -> IO.inspect({:wrong_owner, sync, datasync})
      {:DOWN, ^monitor, :process, ^child, reason} -> :erlang.error({:sync_owner_probe_failed, reason})
    end

    receive do
      {:DOWN, ^monitor, :process, ^child, :normal} -> :ok
      {:DOWN, ^monitor, :process, ^child, reason} -> :erlang.error({:sync_owner_probe_failed, reason})
    end

    IO.inspect({:right_owner, :file.sync(raw), :file.datasync(raw)})
    :ok = :file.close(raw)
  end

  defp try_raw_sync(file) do
    try do
      :file.sync(file)
    catch
      :error, reason -> reason
    end
  end

  defp try_raw_datasync(file) do
    try do
      :file.datasync(file)
    catch
      :error, reason -> reason
    end
  end
end
