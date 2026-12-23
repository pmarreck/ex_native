defmodule NativeCookedFileProtocolOracle do
  def main do
    :ok = File.write("text", "a\r\né\n")
    {:ok, device} = :file.open("text", [:binary, :read])
    IO.inspect(is_pid(device))
    IO.inspect(io_request(device, :getopts))
    IO.inspect(io_request(device, {:get_line, :latin1, :""}))
    IO.inspect(file_request(device, {:position, :cur}))
    IO.inspect(file_request(device, {:pread, 3, 2}))
    IO.inspect(file_request(device, {:position, :cur}))
    IO.inspect(io_request(device, {:setopts, [:list, {:encoding, :unicode}]}))
    IO.inspect(io_request(device, :getopts))
    IO.inspect(file_request(device, {:position, 0}))
    IO.inspect(io_request(device, {:get_chars, :unicode, :"", 3}))
    IO.inspect(file_request(device, {:position, :cur}))

    caller = self()
    {child, monitor} = spawn_monitor(fn -> send(caller, {:child_read, :file.read(device, 1)}) end)
    receive do
      {:child_read, result} -> IO.inspect(result)
    end
    receive do
      {:DOWN, ^monitor, :process, ^child, :normal} -> :ok
    end

    monitor = Process.monitor(device)
    ref = make_ref()
    send(device, {:file_request, self(), ref, :close})
    receive do
      {:file_reply, ^ref, result} -> IO.inspect({:reply, result})
      {:DOWN, ^monitor, :process, ^device, _reason} -> exit(:close_reply_order)
    end
    receive do
      {:DOWN, ^monitor, :process, ^device, :normal} -> IO.inspect({:down, :normal})
      {:DOWN, ^monitor, :process, ^device, _reason} -> exit(:close_exit_reason)
    end
    IO.inspect(:file.read(device, 1))
    IO.inspect(:file.close(device))

    {:ok, device} = :file.open("text", [:binary, :read, {:encoding, :utf8}])
    IO.inspect(:file.position(device, 3))
    IO.inspect(:file.pread(device, 3, 1))
    IO.inspect(:file.position(device, :cur))
    IO.inspect(io_request(device, {:get_chars, :unicode, :"", 1}))
    IO.inspect(:file.close(device))

    {:ok, writer} = :file.open("output", [:write, :binary, :unicode])
    IO.inspect(:file.write(writer, ["a", [233]]))
    IO.inspect(:file.close(writer))
    IO.inspect(File.read("output"))
    opener_exit()
    write_error()
    IO.puts("completed")
  end

  def io_before_open do
    IO.puts("a")
    {:ok, device} = :file.open("io_before_open.txt", [:write, :binary])
    :ok = :file.close(device)
    {:ok, reader} = :file.open("io_before_open.txt", [:read, :binary])
    :ok = :file.close(reader)
    IO.puts("ok")
  end

  defp opener_exit do
    parent = self()
    token = make_ref()

    {opener, opener_ref} =
      spawn_monitor(fn ->
        {:ok, device} = :file.open("text", [:binary])
        send(parent, {:opener_device, token, device})

        receive do
          {:opener_done, ^token} -> :ok
        end
      end)

    device =
      receive do
        {:opener_device, ^token, device} -> device
      end

    device_ref = Process.monitor(device)
    IO.inspect(:file.read(device, 1))
    send(opener, {:opener_done, token})

    receive do
      {:DOWN, ^opener_ref, :process, ^opener, :normal} -> :ok
    end

    receive do
      {:DOWN, ^device_ref, :process, ^device, :normal} -> IO.puts("opener cleanup")
      {:DOWN, ^device_ref, :process, ^device, _} -> exit(:owner_exit_reason)
    end

    IO.inspect(:file.read(device, 1))
    IO.inspect(:file.close(device))
  end

  defp write_error do
    {:ok, device} = :file.open("text", [:binary, :read])
    monitor = Process.monitor(device)
    token = make_ref()
    send(device, {:io_request, self(), token, {:put_chars, :latin1, "!"}})

    receive do
      {:io_reply, ^token, {:error, :ebadf}} -> IO.inspect({:write_reply, :ebadf})
      {:io_reply, ^token, _} -> exit(:wrong_write_reply)
      {:DOWN, ^monitor, :process, ^device, _} -> exit(:write_reply_order)
    end

    receive do
      {:DOWN, ^monitor, :process, ^device, :ebadf} -> IO.inspect({:write_down, :ebadf})
      {:DOWN, ^monitor, :process, ^device, _} -> exit(:write_exit_reason)
    end

    IO.inspect(:file.close(device))
  end

  defp file_request(device, request) do
    ref = make_ref()
    send(device, {:file_request, self(), ref, request})
    receive do
      {:file_reply, ^ref, result} -> result
    end
  end

  defp io_request(device, request) do
    ref = make_ref()
    send(device, {:io_request, self(), ref, request})
    receive do
      {:io_reply, ^ref, result} -> result
    end
  end
end
