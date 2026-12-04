defmodule NativeIOOptionsContract do
  def standard do
    IO.inspect(:io.getopts())
    IO.inspect(:io.getopts(:standard_error))
    IO.inspect(:io.getopts(:native_missing_option_device))
  end

  def actors do
    owner = self()
    initial_leader = :erlang.group_leader()
    device = spawn(fn -> serve(owner) end)
    Process.register(device, :native_option_device)

    IO.inspect({:io.getopts(device), observed()})
    IO.inspect({:io.getopts(:native_option_device), observed()})
    :erlang.group_leader(device, owner)
    options = :io.getopts()
    request = observed()
    :erlang.group_leader(initial_leader, owner)
    IO.inspect({options, request})

    IO.inspect(:io.getopts(owner))
    Process.unregister(:native_option_device)
    IO.inspect(:io.getopts(:native_option_device))
    send(device, :stop)
  end

  defp observed do
    receive do
      {:observed_option_request, caller, reference} ->
        {caller === self(), is_reference(reference)}
    end
  end

  defp serve(owner) do
    receive do
      {:io_request, caller, reference, :getopts} when is_pid(caller) ->
        send(owner, {:observed_option_request, caller, reference})
        send(caller, {:io_reply, reference, [binary: false, encoding: :latin1]})
        serve(owner)

      :stop ->
        :ok
    end
  end
end
