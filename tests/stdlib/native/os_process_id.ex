defmodule NativeOperatingSystemProcessIdContract do
  def main do
    [expected] = System.argv()
    IO.inspect(:os.getpid() === String.to_charlist(expected))
    IO.inspect(System.get_pid() === expected)
    IO.inspect(System.pid() === expected)
  end

  def actor do
    [expected] = System.argv()
    parent = self()
    child = spawn(fn -> send(parent, {:os_id, self(), System.pid()}) end)

    receive do
      {:os_id, ^child, host_pid} -> IO.inspect(host_pid === expected)
    end

    main()
  end
end
