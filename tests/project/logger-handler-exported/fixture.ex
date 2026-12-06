defmodule NativeLoggerHandlerExports do
  def main do
    IO.inspect({
      :erlang.function_exported(__MODULE__, :log, 2),
      :erlang.function_exported(__MODULE__, :log, 1),
      :erlang.function_exported(__MODULE__, :removing_handler, 1),
      :erlang.function_exported(__MODULE__, :private_callback, 1),
      function_exported?(__MODULE__, :log, 2)
    })

    IO.inspect({
      :erlang.function_exported(:erlang, :is_atom, 1),
      :erlang.function_exported(:erlang, :is_atom, 2),
      :erlang.function_exported(:logger, :get_primary_config, 0),
      :erlang.function_exported(:not_a_compiled_logger_handler, :log, 2),
      :erlang.function_exported(__MODULE__, :log, -1),
      :erlang.function_exported(__MODULE__, :log, 256)
    })

    IO.inspect({invalid_module(), invalid_name(), invalid_arity(), large_arity(), boxed_arity()})
    :ok = NativeLoggerHandlerExports.Present.log(:probe, %{})
    :ok = NativeLoggerHandlerExports.Absent.log(:probe, %{})
    config = %{tag: :configured}
    IO.inspect({
      adding(NativeLoggerHandlerExports.Present, config) === {:ok, %{tag: :installed}},
      adding(NativeLoggerHandlerExports.Absent, config) === {:ok, config}
    })
    IO.puts("completed")
  end

  def log(_event, config), do: private_callback(config)

  defp adding(module, config) do
    case :erlang.function_exported(module, :adding_handler, 1) do
      true -> module.adding_handler(config)
      false -> {:ok, config}
    end
  end

  defp private_callback(_value), do: :ok

  defp invalid_module do
    check = export_check()
    check.(12, :log, 2)
  catch
    :error, :badarg -> :badarg
  end

  defp invalid_name do
    check = export_check()
    check.(__MODULE__, "log", 2)
  catch
    :error, :badarg -> :badarg
  end

  defp invalid_arity do
    check = export_check()
    check.(__MODULE__, :log, :wrong)
  catch
    :error, :badarg -> :badarg
  end


  defp export_check, do: :erlang.make_fun(:erlang, :function_exported, 3)

  defp large_arity do
    :erlang.function_exported(__MODULE__, :log, 576_460_752_303_423_487)
  end

  defp boxed_arity do
    :erlang.function_exported(__MODULE__, :log, 576_460_752_303_423_488)
  catch
    :error, :badarg -> :badarg
  end
end

defmodule NativeLoggerHandlerExports.Present do
  def log(_event, _config), do: :ok
  def adding_handler(config), do: {:ok, %{config | tag: :installed}}
end

defmodule NativeLoggerHandlerExports.Absent do
  def log(_event, _config), do: :ok
end
