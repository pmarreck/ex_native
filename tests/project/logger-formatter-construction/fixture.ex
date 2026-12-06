defmodule NativeLoggerFormatterConfiguration do
  @compile {:no_warn_undefined, ExNative.Native.LoggerFormatterConfiguration}

  def main do
    :ok = Application.put_env(:logger, :truncate, 23)
    :ok = Application.put_env(:logger, :utc_log, false)
    :ok = Application.put_env(:elixir, :ansi_enabled, false)
    show([])
    show([format: "[$level] $message", truncate: 6, metadata: [:request_id], utc_log: true,
      colors: [enabled: true, error: :magenta, info: :green, warning: :red, debug: :yellow]])
    show([format: {NativeLoggerFormatterConfiguration, :custom}, truncate: :infinity,
      metadata: :all, colors: [enabled: false]])
    :ok = Application.put_env(:elixir, :ansi_enabled, true)
    :ok = Application.put_env(:logger, :utc_log, true)
    show([truncate: false, metadata: nil, colors: false, utc_log: false])
    IO.puts("completed")
  end

  defp show(options) do
    {module, %Logger.Formatter{} = settings} = ExNative.Native.LoggerFormatterConfiguration.build(options)
    %{template: template, truncate: truncate, metadata: metadata, colors: colors, utc_log?: utc?} = settings
    %{emergency: emergency, alert: alert, critical: critical, error: error, warning: warning,
      notice: notice, info: info, debug: debug, enabled: enabled} = colors
    IO.inspect({module, template, truncate, metadata, utc?})
    IO.inspect({emergency, alert, critical, error, warning, notice, info, debug, enabled?(enabled)})
  end

  defp enabled?(call) when is_function(call, 0), do: call.()
  defp enabled?(value), do: value
end
