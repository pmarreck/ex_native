defmodule NativeErlangMatchErrorContract do
  def main do
    IO.inspect(both(fn -> bad_map(1) end))
    IO.inspect(both(fn -> :erlang.error({:badkey, 2}) end))
    IO.inspect(both(fn -> :erlang.error({:case_clause, :missing}) end))
    IO.inspect(both(fn -> :erlang.error({:try_clause, 4}) end))
    IO.inspect(both(fn -> :erlang.error({:else_clause, :missing}) end))
    IO.inspect(both(fn -> :erlang.error({:badfun, :value}) end))
    IO.inspect(both(fn -> :erlang.error({:badmatch, 3}) end))
    IO.inspect(both(fn -> :erlang.error({:opaque, 1}) end))
    IO.puts("completed")
  end

  def actor do
    main()
    {pid, reference} = spawn_monitor(fn -> bad_map(5) end)

    receive do
      {:DOWN, ^reference, :process, ^pid, {reason, [{module, function, arity, _} | _]}} ->
        IO.inspect({reason, module, function, arity})
    end

    IO.puts("actor completed")
  end

  defp bad_map(value), do: :erlang.error({:badmap, value})
  defp both(raise_error), do: {raw(raise_error), normalized(raise_error)}

  defp raw(raise_error) do
    raise_error.()
  catch
    :error, reason -> reason
  end

  defp normalized(raise_error) do
    raise_error.()
  rescue
    error in BadMapError -> {:bad_map, error.term}
    error in KeyError -> {:key, error.key, error.term}
    error in CaseClauseError -> {:case_clause, error.term}
    error in TryClauseError -> {:try_clause, error.term}
    error in WithClauseError -> {:with_clause, error.term}
    error in BadFunctionError -> {:bad_function, error.term}
    error in MatchError -> {:match, error.term}
    ErlangError -> :erlang_error
  end
end
