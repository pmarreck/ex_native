defmodule NativeLoggerCallbackFailures do
  def main do
    :ok = :logger.set_primary_config(:level, :none)
    observe(:error_case, :error, :error_event)
    observe(:throw_case, :throw, :throw_event)
    observe(:exit_case, :exit, :exit_event)
    IO.puts("completed")
  end

  defp observe(id, class, marker) do
    options = %{config: %{class: class}}
    result = :logger.add_handler(id, NativeLoggerReturningCrash, options)

    case result do
      {:error, {:handler_not_added, {:callback_crashed,
        {^class, {:failure, ^marker}, [{NativeLoggerReturningCrash, :fail, 1,
                                      [{:file, file}, {:line, line}]}]}}}}
          when :erlang.andalso(is_list(file), is_integer(line)) ->
        IO.inspect({:caught, id, class, marker, line})
      _ -> IO.inspect({:unexpected, id})
    end

    IO.inspect({:rollback, :logger.get_handler_config(id) === {:error, {:not_found, id}}})
  end
end

defmodule NativeLoggerReturningCrash do
  def adding_handler(%{config: %{class: class}}), do: fail(class)

  defp fail(:error), do: :erlang.error({:failure, :error_event})
  defp fail(:throw), do: :erlang.throw({:failure, :throw_event})
  defp fail(:exit), do: :erlang.exit({:failure, :exit_event})

  def log(_event, _config), do: :ok
end
