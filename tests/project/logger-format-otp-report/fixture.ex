defmodule NativeLoggerReport do
  def main do
    print(:logger.format_report([]))
    print(:logger.format_report([?a, [?β, ?\n], 0x1F600]))
    print(:logger.format_report([1, 2, 3]))
    print(:logger.format_report([{:name, [?β]}, {:count, 17}, {:null, []}]))
    print(:logger.format_report([{:binary, "alpha"}, {:invalid, [0, 27]}]))
    print(:logger.format_report([:status, {:mode, :live}, {:chars, [?é]}, :done]))
    {template, arguments} = map_report()
    segments = :binary.split(:erlang.list_to_binary(template), "\n", [:global])
    IO.inspect(:lists.sort(entries(segments, arguments, [])))
    print(:logger.format_report(:atom))
    print(:logger.format_report("binary"))
    print(:logger.format_otp_report(%{label: {:probe, :report}, report: [count: 17]}))
    print(:logger.format_otp_report([count: 17]))
    print(:logger.format_otp_report(%{label: :plain}))
    IO.puts("completed")
  end

  defp print({template, arguments}), do: IO.inspect({template, arguments})

  def raw_map_order do
    {_template, [first, _, second, _]} = map_report()
    IO.inspect([first, second])
  end

  defp map_report do
    :logger.format_report(%{native_report_name_oracle: [?a, ?β], native_report_counter_oracle: 12})
  end

  defp entries([], [], acc), do: acc

  defp entries([segment | segments], [key, value | arguments], acc),
    do: entries(segments, arguments, [{key, segment, value} | acc])
end
