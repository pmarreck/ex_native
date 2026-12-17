defmodule Independent.Actor do
  def main do
    parent = self()
    send(parent, :later)

    worker =
      spawn(fn ->
        send(parent, {:done, self(), "from a worker"})
      end)

    receive do
      {:done, ^worker, text} -> IO.puts(text)
    end

    receive do
      :later -> IO.puts("saved message")
    after
      0 -> IO.puts("lost message")
    end

    receive do
      :never -> IO.puts("unexpected message")
    after
      0 -> IO.puts("empty mailbox")
    end
  end
end
