defmodule PublicFileOpenContract do
  def main do
    :ok = File.write("text", "a\né\n")
    {:ok, default} = File.open("text")
    IO.inspect(IO.read(default, :line))
    IO.inspect(File.close(default))
    {:ok, chars} = File.open([?t, ?e, ?x, ?t], [:charlist, :utf8])
    IO.inspect(IO.read(chars, :eof))
    IO.inspect(File.close(chars))
    IO.inspect(File.open("text", &IO.read(&1, :line)))
    IO.inspect(File.open("text", [:raw], &:file.read(&1, 2)))

    default = File.open!("text")
    IO.inspect(IO.read(default, :line))
    IO.inspect(File.close(default))
    chars = File.open!("text", [:charlist, :utf8])
    IO.inspect(IO.read(chars, :line))
    IO.inspect(File.close(chars))
    IO.inspect(File.open!("text", &IO.read(&1, :line)))
    IO.inspect(File.open!("text", [:utf8], &IO.read(&1, :eof)))

    {:ok, finished} = File.open("text", fn device -> device end)
    IO.inspect(after_close(finished))

    finished =
      try do
        File.open!("text", [:read], fn device -> throw(device) end)
      catch
        :throw, device -> device
      end

    IO.inspect(after_close(finished))

    try do
      File.open("text", fn device ->
        send(self(), {:retained_public_device, device})
        :erlang.error(%ArgumentError{message: "callback failed"})
      end)
    rescue
      error in ArgumentError -> IO.inspect(Exception.message(error))
    end

    receive do
      {:retained_public_device, device} -> IO.inspect(after_close(device))
    end

    IO.inspect(File.open("absent", [:read], fn _ -> :unused end))
    try do
      File.open!([?a, ?b, ?s, ?e, ?n, ?t], [:read], fn _ -> :unused end)
    rescue
      error in File.Error -> IO.inspect({error.reason, error.action, error.path, Exception.message(error)})
    end

    IO.inspect(File.close(:non_device))
    IO.puts("completed")
  end

  defp after_close(device) do
    monitor = Process.monitor(device)
    receive do
      {:DOWN, ^monitor, :process, ^device, _reason} ->
        {:file.read(device, 1), File.close(device)}
    end
  end
end
