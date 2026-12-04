defmodule NativeIoWriteContract do
  def main do
    IO.inspect(:io.put_chars(["A", 0xE9, [0x1F600]]))
    IO.inspect(:io.put_chars(:standard_io, "raw"))
    IO.inspect(:io.put_chars(:standard_error, ["error", 0x1F600]))
    IO.inspect(IO.write(["A", 0xE9, [0x1F600]]))
    IO.inspect(IO.write(:stdio, "stdout"))
    IO.inspect(IO.write(:stderr, "stderr"))
    IO.inspect(IO.write(:standard_error, "alias"))
    IO.inspect(IO.write(1.25e15))
    IO.inspect(IO.write(123456789012345678901234567890))
    IO.inspect(IO.write(:ready))
    IO.inspect(IO.write(nil))
    IO.inspect(:io.put_chars([]))
    IO.inspect(caught(fn -> :io.put_chars(<<255, 98>>) end))
    IO.inspect(caught(fn -> IO.write(<<255, 98>>) end))
    IO.inspect(caught(fn -> :io.put_chars([97, 0x110000]) end))
    IO.inspect(caught(fn -> :io.put_chars(42) end))
    IO.inspect(IO.puts(:standard_io, ["unicode", 0x1F600]))
    IO.inspect(IO.puts(:standard_error, :line))
    IO.inspect(caught(fn -> IO.puts(:missing_native_output, "text") end))
    IO.write("end")
  end

  def bare do
    :io.put_chars("→")
  end

  defp caught(function) do
    function.()
  catch
    :error, reason -> {:raised, reason}
  end
end
