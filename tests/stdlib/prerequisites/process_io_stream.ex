defmodule NativeProcessIOStreamContract do
  def main do
    owner = self()
    device = spawn(fn -> serve(owner, ["α\n", "β\n"], [<<0, 233>>, <<255>>]) end)
    Process.register(device, :native_stream_device)

    text = IO.stream(device, :line)
    IO.inspect({Enumerable.count(text), Enumerable.member?(text, "α\n"), Enumerable.slice(text)})
    IO.inspect(Enum.take(text, 1))
    IO.inspect(Enum.to_list(text))

    binary = IO.binstream(:native_stream_device, 2)
    IO.inspect(Enum.to_list(binary), binaries: :as_binaries)

    written = Enum.into(["é", "λ"], text)
    IO.inspect(written.raw)
    IO.inspect({observed_write(), observed_write()})

    written = Enum.into([<<233>>, <<0, 255>>], binary)
    IO.inspect({written.raw, observed_write(), observed_write()}, binaries: :as_binaries)
    IO.inspect({rejected_write(binary), observed_write()})

    Process.unregister(:native_stream_device)
    send(device, :stop)
    IO.puts("completed")
  end

  defp rejected_write(stream) do
    Enum.into(["stop"], stream)
  catch
    :error, reason -> reason
  end

  defp observed_write do
    receive do
      {:observed_write, value} -> value
    end
  end

  defp serve(owner, lines, bytes) do
    receive do
      {:io_request, caller, reference, {:get_line, :unicode, []}} when is_pid(caller) ->
        {reply, remaining} = first(lines)
        send(caller, {:io_reply, reference, reply})
        serve(owner, remaining, bytes)

      {:io_request, caller, reference, {:get_chars, :latin1, :"", 2}} when is_pid(caller) ->
        {reply, remaining} = first(bytes)
        send(caller, {:io_reply, reference, reply})
        serve(owner, lines, remaining)

      {:io_request, caller, reference, {:put_chars, :unicode, text}} when is_pid(caller) ->
        send(owner, {:observed_write, text})
        send(caller, {:io_reply, reference, :ok})
        serve(owner, lines, bytes)

      {:io_request, caller, reference, {:put_chars, :latin1, data}} when is_pid(caller) ->
        send(owner, {:observed_write, data})
        reply = case data do
          "stop" -> {:error, :rejected}
          _ -> :ok
        end
        send(caller, {:io_reply, reference, reply})
        serve(owner, lines, bytes)

      :stop -> :ok
    end
  end

  defp first([head | tail]), do: {head, tail}
  defp first([]), do: {:eof, []}
end
