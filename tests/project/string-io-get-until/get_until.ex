defmodule StringIoScanner do
  def until_eof(continuation, :eof), do: {:done, continuation, :eof}
  def until_eof(continuation, chunk), do: {:more, continuation ++ chunk}

  def stop_after_three(_continuation, [a, b, c | extra]), do: {:done, [a, b, c], extra}
  def stop_after_three(continuation, chunk), do: until_eof(continuation, chunk)

  def discard_after_three(_continuation, [a, b, c | _extra]), do: {:done, [a, b, c], :eof}
  def discard_after_three(continuation, chunk), do: until_eof(continuation, chunk)

  def another_eof({:waiting, continuation}, :eof), do: {:done, continuation, :eof}
  def another_eof(continuation, :eof), do: {:more, {:waiting, continuation}}
  def another_eof(continuation, chunk), do: until_eof(continuation, chunk)

  def terminal(continuation, chunk, observer) do
    send(observer, {:scan_step, self(), chunk})
    until_eof(continuation, chunk)
  end
end

defmodule NativeStringIoGetUntil do
  def main do
    observe("abcdefg", :unicode, "", :stop_after_three)
    observe("abcdefg", :unicode, "", :discard_after_three)
    observe("abc\r\nd", :unicode, ">", :until_eof)
    observe("abc\nd", :unicode, ">", :another_eof)
    observe(<<130, 10, 120>>, :unicode, ">", :until_eof)
    observe(<<181, 255, 194, 10>>, :latin1, ">", :until_eof)
    observe_legacy()
    observe_actor()
    NativeStringIoScannerTargets.main()
  end

  defp observe(input, encoding, prompt, scanner) do
    {:ok, device} = StringIO.open(input, capture_prompt: true)
    reply = :io.request(device, {:get_until, encoding, prompt, StringIoScanner, scanner, []})
    IO.inspect({scanner, reply, StringIO.close(device)})
  end

  defp observe_legacy do
    {:ok, device} = StringIO.open(<<181, 255, 10>>, capture_prompt: true)
    reply = :io.request(device, {:get_until, ">", StringIoScanner, :until_eof, []})
    IO.inspect({:legacy, reply, StringIO.close(device)})
  end

  defp observe_actor do
    {:ok, device} = StringIO.open("é\r\nxyz", capture_prompt: true)
    reply = :io.request(device, {:get_until, :unicode, ">", StringIoScanner, :terminal, [self()]})
    IO.inspect({:callback, reply, StringIO.close(device)})

    case is_binary(reply) do
      true ->
        for _ <- [1, 2, 3] do
          receive do
            {:scan_step, sender, chunk} -> IO.inspect({sender == device, chunk})
          after
            0 -> IO.inspect(:missing_scan_step)
          end
        end

      false ->
        :ok
    end
  end
end
defmodule OtherStringIoScanner do
  def until_eof(size, :eof) when is_integer(size), do: {:done, {:other_scanner, size}, :eof}
  def until_eof([], :eof), do: {:done, {:other_scanner, 0}, :eof}
  def until_eof([], chars) when is_list(chars), do: {:more, length(chars)}
  def until_eof(size, chars) when is_integer(size), do: {:more, size + length(chars)}
end

defmodule NativeStringIoScannerTargets do
  def main do
    {:ok, device} = StringIO.open("a\r\nβ", capture_prompt: true)
    IO.inspect(:io.request(device, {:get_until, :unicode, "x", OtherStringIoScanner, :until_eof, []}))
    IO.inspect(StringIO.contents(device))
    IO.inspect(StringIO.close(device))

    {:ok, other} = StringIO.open("a\r\nβ", capture_prompt: true)
    IO.inspect(:io.request(other, {:get_until, :unicode, "x", StringIoScanner, :until_eof, []}))
    IO.inspect(StringIO.close(other))
  end
end
