defmodule ExNative.Native.IOWarning do
  @moduledoc false

  def warn(message, []), do: emit_warning(message, [])

  def warn(message, [{_, _, _, _} | _] = trace) do
    frames = Enum.map(trace, fn entry -> ["\n  ", Exception.format_stacktrace_entry(entry)] end)
    emit_warning(message, frames)
  end

  defp emit_warning(message, frames) do
    IO.write(:stderr, [warning_prefix(IO.ANSI.enabled?()), ?\s, warning_text(message), frames, "\n\n"])
  end

  defp warning_prefix(true), do: [IO.ANSI.yellow(), "warning:", IO.ANSI.reset()]
  defp warning_prefix(_), do: "warning:"

  defp warning_text(data) when is_list(data), do: data
  defp warning_text(other), do: String.Chars.to_string(other)
end
