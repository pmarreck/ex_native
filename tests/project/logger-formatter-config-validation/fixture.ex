defmodule NativeFormatterConfigHandler do
  def log(_event, _config), do: :ok
end

defmodule NativeFormatterConfigWithCheck do
  def check_config(:rejected), do: {:error, {:bad_formatter_option, :rejected}}
  def check_config(:crash), do: :erlang.error(:formatter_check_failed)
  def check_config(_), do: :ok
end

defmodule NativeFormatterConfigWithoutCheck do
  def format(_event, configuration), do: configuration
end

defmodule NativeFormatterConfigProbe do
  def main do
    refused(:shape, :invalid, {:invalid_formatter, :invalid})
    refused(:module, {7, "bytes"}, {:invalid_module, 7})
    accepted(:absent_formatter, {NativeAbsentFormatterConfig, "bytes"})
    accepted(:no_callback, {NativeFormatterConfigWithoutCheck, "bytes"})
    accepted(:callback_accepts, {NativeFormatterConfigWithCheck, "bytes"})
    refused(:callback_refuses, {NativeFormatterConfigWithCheck, :rejected},
      {:bad_formatter_option, :rejected})
    crashes()
    missing = {:error, {:not_found, :formatter_config_probe}}
    true = :logger.get_handler_config(:formatter_config_probe) === missing
    IO.inspect(missing)
    IO.puts("completed")
  end

  defp add(formatter) do
    :logger.add_handler(:formatter_config_probe, NativeFormatterConfigHandler, %{formatter: formatter})
  end

  defp accepted(label, formatter) do
    :ok = add(formatter)
    {:ok, config} = :logger.get_handler_config(:formatter_config_probe)
    true = Map.fetch!(config, :formatter) === formatter
    :ok = :logger.remove_handler(:formatter_config_probe)
    IO.inspect({label, formatter})
  end

  defp refused(label, formatter, reason) do
    true = add(formatter) === {:error, reason}
    IO.inspect({label, reason})
  end

  defp crashes do
    {:error, {:callback_crashed, {kind, reason, [frame | _]}}} =
      add({NativeFormatterConfigWithCheck, :crash})

    {module, function, arity, _location} = frame
    expected = {:callback_crashes, :error, :formatter_check_failed,
                NativeFormatterConfigWithCheck, :check_config, 1}
    true = {:callback_crashes, kind, reason, module, function, arity} === expected
    IO.inspect(expected)
  end
end
