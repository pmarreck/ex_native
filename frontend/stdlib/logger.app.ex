defmodule Logger.App do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.LoggerHandlerController}

  def start(:normal, []) do
    handler = Application.get_env(:logger, :default_handler, [])
    translators = Application.fetch_env!(:logger, :translators)
    case handler do
      [] when is_list(translators) -> start_logger(translators, [])
      false when is_list(translators) -> start_logger(translators, false)
      nil when is_list(translators) -> start_logger(translators, false)
      _ -> {:error, :unsupported_logger_configuration}
    end
  end

  defp start_logger(translators, enabled) do
    previous = :logger.get_primary_config()
    :ok = :logger.set_primary_config(:level, default_level())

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

    saved = take_handler()
    case Supervisor.start_link([], strategy: :one_for_one, name: Logger.Supervisor) do
      {:ok, pid} ->
        :ok = install_handler(enabled)
        {:ok, pid, {previous, saved}}

      error ->
        :ok = stop({previous, saved})
        error
    end
  end

  # Only the primary level accepts this legacy setting. Preserve the
  # original application environment for programs that read it back.
  defp default_level do
    case Application.get_env(:logger, :level, :debug) do
      :warn ->
        IO.warn(":logger :level has been set to :warn in config files, please use :warning instead", [])
        :warning

      level ->
        level
    end
  end

  defp add_metadata([], %{} = metadata), do: metadata

  defp add_metadata([{key, value} | rest], %{} = metadata) do
    add_metadata(rest, Map.put(metadata, key, value))
  end

  def stop, do: Application.stop(:logger)

  def stop({previous, saved}) do
    :ok = :logger.set_primary_config(previous)
    restore_handler(saved)
  end

  defp take_handler, do: ExNative.Native.LoggerHandlerController.suspend_default()

  # Reinstall through add_handler/3. An occupied slot returns an error
  # that Logger ignores. Reading it first would run the new handler's
  # filter_config/1 callback during shutdown.
  defp restore_handler(:none), do: :ok
  defp restore_handler(reinstall) when is_function(reinstall, 0) do
    _ = reinstall.()
    :ok
  end

  defp install_handler(false), do: :ok
  defp install_handler([]) do
    {level, options} =
      case Application.get_env(:logger, :console) do
        legacy when is_list(legacy) ->
          {level, fallback} = Keyword.pop(legacy, :level, :all)
          case Application.fetch_env(:logger, :default_formatter) do
            {:ok, formatter} -> {level, formatter}
            :error ->
              :ok = Application.put_env(:logger, :default_formatter, fallback)
              {level, fallback}
          end
        _ -> {:all, Application.get_env(:logger, :default_formatter, [])}
      end
    config = %{
      level: level,
      module: :logger_std_h,
      filters: [remote_gl: {&:logger_filters.remote_gl/2, :stop}],
      filter_default: :log,
      formatter: Logger.Formatter.new(options)
    }
    case :logger.add_handler(:default, :logger_std_h, config) do
      :ok -> :ok
      {:error, reason} ->
        IO.puts(:stderr, <<"Could not attach default Logger handler: ", inspect(reason)::binary>>)
        :ok
    end
  end
end
