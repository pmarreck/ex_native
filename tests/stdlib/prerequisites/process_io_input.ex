defmodule NativeProcessIOInputContract do
  def main do
    owner = self()
    initial_leader = :erlang.group_leader()
    device = spawn(fn -> serve(owner) end)
    Process.register(device, :native_input_device)

    IO.inspect(:io.get_line(device, "direct?"))
    IO.inspect(observed())
    IO.inspect(IO.getn(:native_input_device, [110, 97, 109, 101, 100, 63], 2))
    IO.inspect(observed())

    :erlang.group_leader(device, owner)
    from_group = IO.gets("group?")
    from_group_request = observed()
    :erlang.group_leader(initial_leader, owner)
    IO.inspect({from_group, from_group_request})

    IO.inspect(:io.get_line(owner, "self?"))
    IO.inspect(:io.get_chars(:native_missing_device, "", 1))
    ending = spawn(fn ->
      receive do
        {:io_request, _, _, _} -> :ok
      end
    end)
    IO.inspect(:io.get_line(ending, "ended?"))

    Process.unregister(:native_input_device)
    send(device, :stop)
  end

  defp observed do
    receive do
      {:observed_request, caller, reference, request} ->
        {is_pid(caller), is_reference(reference), request}
    end
  end

  defp serve(owner) do
    receive do
      {:io_request, caller, reference, {:get_line, :unicode, _prompt} = request}
          when is_pid(caller) ->
        send(caller, {:io_reply, reference, "native line\n"})
        send(owner, {:observed_request, caller, reference, request})
        serve(owner)
      {:io_request, caller, reference, {:get_chars, :unicode, _prompt, 2} = request}
          when is_pid(caller) ->
        send(caller, {:io_reply, reference, [233, 120]})
        send(owner, {:observed_request, caller, reference, request})
        serve(owner)
      :stop -> :ok
    end
  end
end
