defmodule NativeLoggerTemplateRendering do
  def main do
    timestamp = {{7, 3, 9}, {0, 9, 10, 7}}
    message = [?H, "é", ?!]
    template = [:date, " ", :time, " ", :node, " ", :level, "/", :levelpad, "/", :metadata, :message]
    show(template, :info, message, timestamp, [])
    show([:metadata, :levelpad, :message], :warn, message, timestamp, [])
    show([:metadata, :levelpad, :message], :warning, message, timestamp, [])
    IO.inspect(Logger.Formatter.format([], :info, message, timestamp, []))
    IO.inspect(Logger.Formatter.format([:unknown, "!", 42], :info, message, timestamp, []))
    show([:metadata, :message], :notice, "end", timestamp,
      [service: NativeLoggerTemplateRendering, active: false, label: "🧪", count: 4,
       time: 13, absent: nil, omitted: {:opaque, 7}])
    IO.puts("completed")
  end

  defp show(template, level, message, timestamp, metadata) do
    rendered = Logger.Formatter.format(template, level, message, timestamp, metadata)
    IO.inspect(rendered)
    <<text::binary>> = IO.chardata_to_string(rendered)
    IO.puts(text)
  end
end
