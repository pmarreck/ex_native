# `case :ets.info(table)` that only asks whether the table exists, as
# Phoenix.Config.cache/3 does after a failed lookup.
defmodule TableExists do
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
    reference = :ets.new(:exn_unnamed, [:public])
    :exn_open = :ets.info(:exn_open, :name)
    :exn_private = :ets.info(:exn_private, :name)
    :exn_unnamed = :ets.info(reference, :name)
    :undefined = :ets.info(:exn_unnamed, :name)

    IO.inspect(cache(:exn_open, :key))
    IO.inspect(outcome(fn -> cache(:exn_missing, :key) end))
    IO.inspect(outcome(fn -> cache(:exn_private, :key) end))

    IO.inspect(exists(:exn_open))
    IO.inspect(exists(:exn_private))
    IO.inspect(exists(:exn_missing))
    IO.inspect(exists(reference))
    :ets.delete(reference)
    :undefined = :ets.info(reference, :name)
    IO.inspect(exists(reference))
    IO.inspect(outcome(fn -> exists("text") end))
    IO.inspect(outcome(fn -> exists(1) end))
  end

  defp cache(module, key) do
    try do
      :ets.lookup(module, key)
    rescue
      e ->
        case :ets.info(module) do
          :undefined -> raise "could not find ets table for #{inspect(module)}"
          _ -> reraise e, __STACKTRACE__
        end
    else
      [{^key, value}] -> {:cached, value}
      [] -> :none
    end
  end

  defp exists(table) do
    case :ets.info(once(table)) do
      :undefined -> false
      _ -> true
    end
  end

  defp once(table) do
    IO.puts("evaluated")
    table
  end

  defp outcome(call) do
    try do
      call.()
    rescue
      e in RuntimeError ->
        {:runtime, Exception.message(e)}

      e in ArgumentError ->
        [frame | _] = __STACKTRACE__
        {:argument, Exception.message(e), frame}
    end
  end
end

# Uses of the list itself, which has no native form yet.
defmodule TableMetadata do
  def printed, do: IO.inspect(:ets.info(:exn_open))

  def matched do
    case :ets.info(:exn_open) do
      :undefined -> 0
      [_ | _] -> 1
      _ -> 2
    end
  end

  def guarded do
    case :ets.info(:exn_open) do
      list when is_list(list) -> length(list)
      _ -> 0
    end
  end
end
