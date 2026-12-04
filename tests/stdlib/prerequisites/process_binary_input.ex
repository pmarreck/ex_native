defmodule NativeProcessBinaryInputContract do
  def main do
    owner = self()
    initial_leader = :erlang.group_leader()
    device = spawn(fn -> serve(owner) end)
    Process.register(device, :native_raw_input_device)

    IO.inspect({:direct, :file.read(device, 2), observed()}, binaries: :as_binaries)
    IO.inspect({:named, IO.binread(:native_raw_input_device, :line), observed()})

    :erlang.group_leader(device, owner)
    data = IO.binread(2)
    request = observed()
    :erlang.group_leader(initial_leader, owner)
    IO.inspect({:group, data, request}, binaries: :as_binaries)

    IO.inspect({:eof, :file.read(device, 1), observed()})
    IO.inspect({:self, :file.read_line(owner)})
    IO.inspect({:missing, :file.read(:native_missing_raw_device, 1)})
    IO.inspect({:invalid_count, :file.read(device, -1)})
    IO.inspect({:invalid_device, :file.read_line(42)})

    ending = spawn(fn ->
      receive do
        {:io_request, _, _, _} -> :ok
      end
    end)
    IO.inspect({:terminated, :file.read_line(ending)})

    Process.unregister(:native_raw_input_device)
    send(device, :stop)
  end

  defp observed do
    receive do
      {:observed_request, reference, request} -> {is_reference(reference), request}
    end
  end

  defp serve(owner) do
    receive do
      {:io_request, caller, reference, {:get_chars, :latin1, _, 2} = request}
          when is_pid(caller) ->
        send(caller, {:io_reply, reference, <<233, 120>>})
        send(owner, {:observed_request, reference, request})
        serve(owner)

      {:io_request, caller, reference, {:get_chars, :latin1, _, 1} = request}
          when is_pid(caller) ->
        send(caller, {:io_reply, reference, :eof})
        send(owner, {:observed_request, reference, request})
        serve(owner)

      {:io_request, caller, reference, {:get_line, :latin1, _} = request}
          when is_pid(caller) ->
        send(caller, {:io_reply, reference, [233, 10]})
        send(owner, {:observed_request, reference, request})
        serve(owner)

      :stop -> :ok
    end
  end
end
