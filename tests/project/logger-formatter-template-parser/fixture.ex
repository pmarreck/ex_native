defmodule NativeLoggerTemplateParser do
  @compile {:no_warn_undefined, ExNative.Native.LoggerFormatPattern}

  def main do
    show(nil)
    show("")
    show("$message")
    show("$time $date [$level] $metadata$message\n")
    show("$time$metadata$level$message$date$node")
    show({NativeLoggerTemplateParser, :example})
    show({"format", :example})
    show({:invalid})
    show(17)
    show("before$LEVEL")
    show("$LEVEL")
    show("before $09 and $$$")
    show("$09")
    show("$")
    show("$$level")
    show("prefix $$level")
    show("$unknown")
    show("$foo_bar")
    show("$foo9")
    show("🧪 $level: café")
    show(<<255, ?$, ?t, ?i, ?m, ?e>>)
    show("$méta")
    show("x$é")
    show("$levelpad")
    IO.puts("completed")
  end

  defp show(input) do
    try do
      IO.inspect(ExNative.Native.LoggerFormatPattern.parse(input))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
      _error in FunctionClauseError -> IO.puts("function clause")
    end
  end
end
