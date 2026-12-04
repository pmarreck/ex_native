defmodule NativeProcessBinaryOutputContract do
  def main do
    owner = self()
    initial_leader = :erlang.group_leader()
    device = spawn(fn -> serve(owner) end)
    Process.register(device, :native_raw_output_device)

    IO.inspect({:direct, :file.write(device, [0, [233] | <<255>>]), observed()})
    IO.inspect({:named, :file.write(:native_raw_output_device, <<128>>), observed()})
    IO.inspect({:public_named, IO.binwrite(:native_raw_output_device, <<128>>), observed()})

    :erlang.group_leader(device, owner)
    result = :file.write(:standard_io, <<255, 0>>)
    request = observed()
    public_result = IO.binwrite(<<255, 0>>)
    public_request = observed()
    :erlang.group_leader(initial_leader, owner)
    IO.inspect({:group, result, request})
    IO.inspect({:public_group, public_result, public_request})

    IO.inspect({:rejected, :file.write(device, "stop"), observed()})
    IO.inspect({:public_rejected, public_error(device, "stop"), observed()})
    IO.inspect({:public_badarg, public_badarg(device), observed()})
    IO.inspect({:self, :file.write(owner, <<1>>)})
    IO.inspect({:missing, :file.write(:native_missing_output_device, <<1>>)})
    IO.inspect({:invalid_data, :file.write(device, [256])})
    IO.inspect({:invalid_device, :file.write(9, <<1>>)})

    ending = spawn(fn ->
      receive do
        {:io_request, _, _, _} -> :ok
      end
    end)
    IO.inspect({:terminated, :file.write(ending, <<1>>)})
    IO.inspect({:public_missing, public_error(:native_missing_output_device, <<1>>)})

    Process.unregister(:native_raw_output_device)
    send(device, :stop)
    IO.puts("completed")
  end

  defp public_error(device, bytes) do
    IO.binwrite(device, bytes)
  catch
    :error, reason -> reason
  end

  defp public_badarg(device) do
    IO.binwrite(device, "invalid")
  rescue
    error in ArgumentError -> error.message
  end

  defp observed do
    receive do
      {:observed_request, reference, {:put_chars, encoding, bytes}} ->
        {is_reference(reference), encoding, :erlang.binary_to_list(bytes)}
    end
  end

  defp serve(owner) do
    receive do
      {:io_request, caller, reference, {:put_chars, :latin1, bytes} = request}
          when is_pid(caller) ->
        reply =
          case bytes do
            <<128>> -> :accepted
            "stop" -> {:error, :rejected}
            "invalid" -> {:error, :badarg}
            _ -> :ok
          end

        send(caller, {:io_reply, reference, reply})
        send(owner, {:observed_request, reference, request})
        serve(owner)

      :stop -> :ok
    end
  end
end
