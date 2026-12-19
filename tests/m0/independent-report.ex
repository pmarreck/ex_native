defmodule ReportOrder do
  def run do
    report = %{msg: {:string, "ready"}, meta: %{time: 10, file: "node.ex"}, level: :info}
    {:report, ^report} = IO.inspect({:report, report}, width: :infinity)
    IO.puts(inspect({:report, report}, custom_options: [sort_maps: true]))
  end
end
