defmodule NativeLoggerCallbackStackPrefix do
  def main do
    :ok = :logger.set_primary_config(:level, :none)
    result = :logger.add_handler(:stack_prefix_fixture, NativeLoggerNestedFailure, %{config: :error})

    case result do
      {:error, {:handler_not_added, {:callback_crashed, {:error, :nested_failure,
        [{NativeLoggerNestedFailure, :fail, 1, [{:file, first_file}, {:line, first_line}]},
         {NativeLoggerNestedFailure, :adding_handler, 1,
          [{:file, caller_file}, {:line, caller_line}]}]}}}}
          when :erlang.andalso(is_list(first_file), is_list(caller_file)) ->
        IO.inspect({:callback_frames, first_line, caller_line, first_file === caller_file})
      _ -> IO.puts("different frames")
    end

    absent = {:error, {:not_found, :stack_prefix_fixture}}
    IO.inspect({:rollback, :logger.get_handler_config(:stack_prefix_fixture) === absent})
    IO.puts("completed")
  end
end

defmodule NativeLoggerNestedFailure do
  def adding_handler(%{config: class} = config) do
    case fail(class) do
      :continue -> {:ok, config}
    end
  end

  defp fail(:error), do: :erlang.error(:nested_failure)
  defp fail(:continue), do: :continue

  def log(_event, _config), do: :ok
end
