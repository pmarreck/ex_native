defmodule NativeLoggerStandardDevice do
  def main do
    :ok = :logger.set_primary_config(:level, :all)
    IO.inspect({:missing, sync_result(:standard_probe)})
    IO.inspect({:bad_id, :logger_std_h.filesync(7)})
    exercise(:standard_io, "message on stdout")
    exercise(:standard_error, "message on stderr")
    IO.inspect({:removed, sync_result(:standard_probe)})
    IO.puts("completed")
  end

  defp exercise(type, message) do
    options = %{
      formatter: {__MODULE__, "[log] "},
      config: %{type: type},
      level: :info
    }

    :ok = :logger.add_handler(:standard_probe, :logger_std_h, options)
    {:ok, handler} = :logger.get_handler_config(:standard_probe)
    %{type: configured, filesync_repeat_interval: repeat} = handler.config
    expected = {type, :no_repeat, {__MODULE__, "[log] "}}
    true = {configured, repeat, handler.formatter} === expected
    IO.inspect(expected)
    :ok = :logger.debug("suppressed")
    :ok = :logger.info(message)
    :ok = :logger_std_h.filesync(:standard_probe)
    :ok = :logger.remove_handler(:standard_probe)
  end

  defp sync_result(id) do
    try do
      :logger_std_h.filesync(id)
    catch
      :exit, reason -> {:exit, reason}
    end
  end

  def format(%{msg: {:string, text}}, prefix), do: [prefix, text, ?\n]
end
