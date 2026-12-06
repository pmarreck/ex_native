defmodule NativeCaughtStacktrace do
  def main do
    IO.inspect(capture(:error))
    IO.inspect(capture(:throw))
    IO.inspect(capture(:exit))
    IO.puts("completed")
  end

  defp capture(action) do
    try do
      source_failure(action)
    catch
      kind, reason -> {kind, reason, top(__STACKTRACE__)}
    end
  end

  defp top([{module, function, arity, [{:file, file}, {:line, line}]} | _rest]) do
    {module, function, arity, is_list(file), line}
  end

  defp source_failure(:error), do: :erlang.error({:failed, :error_event})
  defp source_failure(:throw), do: :erlang.throw({:failed, :throw_event})
  defp source_failure(:exit), do: :erlang.exit({:failed, :exit_event})
end
