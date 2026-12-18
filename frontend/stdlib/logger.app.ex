defmodule ExNative.Std.Logger.App do
  @moduledoc false

  def start(:normal, []) do
    handler = Application.get_env(:logger, :default_handler)
    translators = Application.fetch_env!(:logger, :translators)
    case {handler, :logger.get_handler_config(:default)} do
      {false, {:error, {:not_found, :default}}} when is_list(translators) ->
        start_without_default_handler(translators)
      _ -> {:error, :unsupported_logger_configuration}
    end
  end

  defp start_without_default_handler(translators) do
    previous = :logger.get_primary_config()
    :ok = :logger.set_primary_config(:level, Application.get_env(:logger, :level, :debug))

    case Application.fetch_env!(:logger, :metadata) do
      [] -> :ok
      entries -> :ok = :logger.set_primary_config(:metadata, add_metadata(entries, previous.metadata))
    end

    policy = %{
      otp: Application.fetch_env!(:logger, :handle_otp_reports),
      sasl: Application.fetch_env!(:logger, :handle_sasl_reports),
      translators: translators
    }

    :ok = :logger.add_primary_filter(:logger_process_level, {&Logger.Utils.process_level/2, []})
    :ok = :logger.add_primary_filter(:logger_translator, {&Logger.Utils.translator/2, policy})

    case Supervisor.start_link([], strategy: :one_for_one, name: Logger.Supervisor) do
      {:ok, pid} ->
        {:ok, pid, previous}

      error ->
        :ok = stop(previous)
        error
    end
  end

  defp add_metadata([], %{} = metadata), do: metadata

  defp add_metadata([{key, value} | rest], %{} = metadata) do
    add_metadata(rest, Map.put(metadata, key, value))
  end

  def stop, do: Application.stop(:logger)
  def stop(previous), do: :logger.set_primary_config(previous)
end
