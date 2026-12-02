defmodule NativeActorDictionary do
  def main do
    IO.inspect(Process.put({:job, 1}, "root"))
    IO.inspect(:erlang.get({:job, 1}))
    parent = self()
    first = spawn(fn -> worker(parent, "first") end)
    second = spawn(fn -> worker(parent, "second") end)
    IO.inspect(ready(first))
    IO.inspect(ready(second))

    IO.inspect(Process.get({:job, 1}, fallback()))
    send(second, :read)
    send(first, :read)
    IO.inspect(read(first))
    IO.inspect(read(second))
    IO.inspect(Process.delete({:job, 1}))
    IO.inspect(:erlang.get({:job, 1}))

    IO.inspect(:erlang.put({:job, 1}, :undefined))
    IO.inspect(Process.get({:job, 1}, :fallback))
    IO.inspect(Process.put({:job, 1}, :ready))
    IO.inspect(:erlang.erase({:job, 1}))
    IO.inspect(:erlang.put(:atom_only, :undefined))
    IO.inspect(Process.delete(:atom_only))
  end

  defp worker(parent, value) do
    old = Process.put({:job, 1}, value)
    send(parent, {:dictionary_ready, self(), old})

    receive do
      :read ->
        value = Process.delete({:job, 1})
        send(parent, {:dictionary_value, self(), value, Process.get({:job, 1})})
    end
  end

  defp ready(pid) do
    receive do
      {:dictionary_ready, ^pid, old} -> old
    end
  end

  defp read(pid) do
    receive do
      {:dictionary_value, ^pid, value, after_delete} -> {value, after_delete}
    end
  end

  defp fallback do
    IO.puts("evaluated default")
    :fallback
  end
end
