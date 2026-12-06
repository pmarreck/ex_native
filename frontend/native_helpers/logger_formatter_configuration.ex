defmodule ExNative.Native.LoggerFormatterConfiguration do
  @moduledoc false
  @compile {:no_warn_undefined, ExNative.Native.LoggerFormatPattern}

  def build(options) do
    template = ExNative.Native.LoggerFormatPattern.parse(Keyword.get(options, :format))
    colors = colors(Keyword.get(options, :colors))
    truncate = truncate_option(Keyword.get(options, :truncate))
    metadata = fallback(Keyword.get(options, :metadata), [])
    utc? = Keyword.get(options, :utc_log, Application.fetch_env!(:logger, :utc_log))
    {Logger.Formatter,
     %Logger.Formatter{
       template: template,
       truncate: truncate,
       metadata: metadata,
       colors: colors,
       utc_log?: utc?
     }}
  end

  defp fallback(nil, default), do: default
  defp fallback(false, default), do: default
  defp fallback(value, _default), do: value

  defp truncate_option(value) when :erlang.orelse(value === nil, value === false),
    do: Application.fetch_env!(:logger, :truncate)

  defp truncate_option(value), do: value

  defp colors(nil), do: colors([])
  defp colors(false), do: colors([])

  defp colors(options) when is_list(options) do
    high = color_option(options, :error, :red)
    low = color_option(options, :info, :normal)
    %{
      emergency: high,
      alert: high,
      critical: high,
      error: high,
      warning: color_option(options, :warning, :yellow),
      notice: low,
      info: low,
      debug: color_option(options, :debug, :cyan),
      enabled: color_option(options, :enabled, &IO.ANSI.enabled?/0)
    }
  end

  defp color_option(options, key, default) do
    case :lists.keyfind(key, 1, options) do
      {^key, value} -> value
      false -> default
    end
  end
end
