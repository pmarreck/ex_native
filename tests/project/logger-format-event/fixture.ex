defmodule NativeLoggerFormatEvent do
  def main do
    :ok = Application.put_env(:logger, :translator_inspect_opts, [])
    IO.inspect(Logger.Formatter.format_event(%{msg: {:string, "héllo"}, meta: %{}}, 3))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:string, "héllo"}, meta: %{}}, :infinity))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:string, ["α", [?β | "γ"]]}, meta: %{}}, 5))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:string, ["α", :invalid]}, meta: %{}}, 20))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:report, %{code: 3, label: "event"}}, meta: %{}}, :infinity))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:report, [code: 4, label: "other"]}, meta: %{}}, 11))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:report, %{label: "callback"}},
      meta: %{report_cb: &callback/1}}, 6))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:report, %{label: "callback"}},
      meta: %{report_cb: &callback_options/2}}, 6))
    IO.inspect(Logger.Formatter.format_event(%{msg: {:report, %{label: "otp callback"}},
      meta: %{report_cb: &:logger.format_otp_report/1}}, :infinity))
    IO.puts("completed")
  end

  defp callback(%{label: label}), do: {:string, label}

  defp callback_options(%{label: label}, %{depth: :unlimited, chars_limit: 6, single_line: false}),
    do: [label, " custom"]
end
