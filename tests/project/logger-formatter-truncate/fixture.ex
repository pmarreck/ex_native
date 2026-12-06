defmodule NativeLoggerFormatterTruncate do
  def main do
    IO.inspect(Logger.Formatter.truncate("foo", 4))
    IO.inspect(Logger.Formatter.truncate("foo", 3))
    IO.inspect(Logger.Formatter.truncate("foo", 2))
    IO.inspect(Logger.Formatter.truncate("olá", 3))
    IO.inspect(Logger.Formatter.truncate("olá", 4))
    IO.inspect(Logger.Formatter.truncate("áááááá:", 10))
    IO.inspect(Logger.Formatter.truncate("𠜎𠜱𠝹𠱓", 15))
    IO.inspect(Logger.Formatter.truncate([?o, ?l, ?á], 2))
    IO.inspect(Logger.Formatter.truncate([?o, ?l | "á"], 3))
    IO.inspect(Logger.Formatter.truncate([?o, ?l | "á"], 4))
    IO.inspect(Logger.Formatter.truncate(["foo", ["é", ?z], "tail"], 6))
    IO.inspect(Logger.Formatter.truncate(["foo", [?é, ?z], "tail"], 4))
    IO.inspect(Logger.Formatter.truncate(<<128, 65, 128, 192, 192, 66>>, 5))
    IO.inspect(Logger.Formatter.truncate(<<65, 128, 192, 66, 128, 192>>, 5))
    IO.inspect(Logger.Formatter.truncate("ááááááé", 13))
    IO.inspect(Logger.Formatter.truncate(<<65, 128, 128, 128, 128, 128, 128, 128, 128,
                                          128, 128, 128, 128, 128, 128, 66>>, 15))
    IO.inspect(Logger.Formatter.truncate(<<128, 129, 130>>, :infinity))
    IO.inspect(Logger.Formatter.truncate([123 | "tail"], :infinity))
    IO.inspect(Logger.Utils.truncate_n(0x110000, 3))
    IO.inspect(Logger.Utils.truncate_n("ignored", -2))
    IO.inspect(Logger.Utils.truncate_n(["string", :ignored], 1))
    IO.inspect(Logger.Utils.truncate_n(?a, 0))
    invalid_argument(:bad)
    invalid_limit(-1)
    IO.puts("completed")
  end

  defp invalid_argument(value) do
    try do
      Logger.Formatter.truncate(value, 10)
      IO.puts("unexpected")
    rescue
      err in ArgumentError -> IO.puts(Exception.message(err))
    end
  end

  defp invalid_limit(limit) do
    try do
      Logger.Formatter.truncate("text", limit)
      IO.puts("unexpected")
    catch
      :error, reason -> IO.inspect(reason)
    end
  end
end
