defmodule NativeLoggerDefaultFormatter do
  def main do
    :ok = Application.put_env(:logger, :truncate, 23)
    :ok = Application.put_env(:logger, :utc_log, false)
    :ok = Application.put_env(:elixir, :ansi_enabled, false)
    show()
    :ok = Application.put_env(:logger, :truncate, 42)
    :ok = Application.put_env(:logger, :utc_log, true)
    :ok = Application.put_env(:elixir, :ansi_enabled, true)
    show()
    IO.puts("completed")
  end

  defp show do
    {module, %Logger.Formatter{} = settings} = Logger.Formatter.new()
    %{template: template, truncate: truncate, metadata: metadata, colors: colors, utc_log?: utc?} = settings
    %{emergency: emergency, alert: alert, critical: critical, error: error, warning: warning,
      notice: notice, info: info, debug: debug, enabled: enabled} = colors
    true = enabled === &IO.ANSI.enabled?/0
    IO.inspect({module, template, truncate, metadata, utc?})
    IO.inspect({emergency, alert, critical, error, warning, notice, info, debug, enabled.()})
  end
end
