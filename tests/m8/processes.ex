defmodule NativeActorProcesses do
  def main do
    parent = self()
    payload = String.duplicate("abc", 64)
    child =
      spawn(fn ->
        send(parent, {:child, self(), payload})
        receive do
        after
          :infinity -> :ok
        end
      end)

    IO.puts(is_pid(child))
    IO.puts(parent === child)
    IO.puts(parent === self())
    sent = send(child, {:parent, parent, payload})
    {:parent, ^parent, original} = sent
    IO.puts(byte_size(original))
  end
end
