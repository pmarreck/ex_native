defmodule NativeErlangAtomErrorContract do
  def main do
    IO.inspect(raw())
    observe([:rejected, :badarg, :badarith, :system_limit, :cond_clause, :undef, :function_clause])
    IO.puts("completed")
  end

  def actor do
    main()
    monitored(:rejected)
    monitored(:system_limit)
    IO.puts("actor completed")
  end

  defp raw do
    observe_raw([:rejected, :badarg, :badarith, :system_limit, :cond_clause, :undef, :function_clause])
  end

  defp observe_raw([]), do: []
  defp observe_raw([reason | rest]), do: [caught(reason) | observe_raw(rest)]

  defp observe([]), do: :ok

  defp observe([reason | rest]) do
    IO.inspect({reason, normalized(reason)})
    observe(rest)
  end

  defp caught(reason) do
    fail(reason)
  catch
    :error, observed -> observed
  end

  defp normalized(reason) do
    fail(reason)
  rescue
    error in ArgumentError -> {:argument, error.message}
    error in ArithmeticError -> {:arithmetic, error.message}
    error in SystemLimitError -> {:system_limit, error.message}
    CondClauseError -> :cond_clause
    UndefinedFunctionError -> :undef
    error in FunctionClauseError -> {:function_clause, error.module, error.function, error.arity}
    ErlangError -> :erlang_error
  end

  defp monitored(reason) do
    {pid, monitor} = spawn_monitor(fn -> fail(reason) end)

    receive do
      {:DOWN, ^monitor, :process, ^pid, {observed, [{module, function, arity, _} | _]}} ->
        IO.inspect({observed, module, function, arity})
    end
  end

  defp fail(reason), do: :erlang.error(reason)
end
