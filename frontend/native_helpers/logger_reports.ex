defmodule ExNative.Native.LoggerReports do
  @moduledoc false

  def otp_report(%{label: _, report: report}), do: report(report)
  def otp_report(report), do: report(report)

  def report(data) when is_map(data), do: report(Map.to_list(data))

  def report(data) do
    case flattened(data) do
      {:ok, []} -> {directive(?p), [[]]}
      {:ok, list} ->
        case :io_lib.printable_unicode_list(list) do
          true -> {directive(?s), [list]}
          false -> fields(data, [], [])
        end

      :invalid -> {directive(?p), [data]}
    end
  end

  defp flattened(value) do
    try do
      {:ok, :lists.flatten(value)}
    catch
      :error, _ -> :invalid
    end
  end

  defp fields([], fragments, arguments),
    do: {:lists.flatten(:lists.reverse(fragments)), :lists.reverse(arguments)}

  defp fields([{key, value} | tail], fragments, arguments) do
    control =
      case flattened(value) do
        {:ok, [_ | _] = list} ->
          case :io_lib.printable_unicode_list(list) do
            true -> ?s
            false -> ?p
          end

        _ -> ?p
      end

    template = [?\s, ?\s, ?\s, ?\s, ?~, ?t, ?p, ?:, ?\s | directive(control)]
    fields(tail, prepend_segment(template, fragments), [value, key | arguments])
  end

  defp fields([value | tail], fragments, arguments) do
    template = [?\s, ?\s, ?\s, ?\s | directive(?p)]
    fields(tail, prepend_segment(template, fragments), [value | arguments])
  end

  defp directive(control), do: [?~, ?t, control]

  defp prepend_segment(template, []), do: [template]

  defp prepend_segment(template, fragments), do: [template, ?\n | fragments]
end
