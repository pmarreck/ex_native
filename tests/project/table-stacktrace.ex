# Failed calls of ets, and the shape of Phoenix.Config.cache/3.
#
# This is the info/2 variant: Phoenix itself calls :ets.info/1, which has no
# native adapter yet. Do not read this program as proof for Phoenix's call.
defmodule TableStack do
  def run do
    owner = self()

    spawn(fn ->
      :ets.new(:exn_private, [:named_table, :private])
      send(owner, :ready)

      receive do
        :stop -> :ok
      end
    end)

    receive do
      :ready -> :ok
    end

    :ets.new(:exn_open, [:named_table, :public])
    :ets.insert(:exn_open, {:key, 1})

    IO.inspect(cache(:exn_open, :key))
    IO.inspect(outcome(fn -> cache(:exn_missing, :key) end))
    IO.inspect(outcome(fn -> cache(:exn_private, :key) end))

    each(fn table -> :ets.lookup(table, :key) end)
    each(fn table -> :ets.member(table, :key) end)
    each(fn table -> :ets.insert(table, {:key, 2}) end)
    each(fn table -> :ets.insert_new(table, {:key, 3}) end)
    each(fn table -> :ets.lookup_element(table, :key, 2) end)
    each(fn table -> :ets.lookup_element(table, :other, 2) end)
    each(fn table -> :ets.lookup_element(table, :key, 9) end)
    each(fn table -> :ets.take(table, :other) end)
    each(fn table -> :ets.delete(table, :key) end)
  end

  defp cache(module, key) do
    try do
      :ets.lookup(module, key)
    rescue
      e ->
        case :ets.info(module, :size) do
          :undefined -> raise "could not find ets table for #{inspect(module)}"
          _ -> reraise e, __STACKTRACE__
        end
    else
      [{^key, value}] -> {:cached, value}
      [] -> :none
    end
  end

  defp outcome(call) do
    try do
      call.()
    rescue
      e in RuntimeError -> {:runtime, Exception.message(e)}
      e in ArgumentError -> {:argument, Exception.message(e), hd(__STACKTRACE__)}
    end
  end

  defp each(call) do
    IO.inspect(attempt(call, :exn_open))
    IO.inspect(attempt(call, :exn_missing))
    IO.inspect(attempt(call, :exn_private))
  end

  defp attempt(call, table) do
    try do
      {:ok, call.(table)}
    rescue
      e in ArgumentError -> {:error, Exception.message(e), hd(__STACKTRACE__)}
    end
  end
end
