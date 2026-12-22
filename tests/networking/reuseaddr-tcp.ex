defmodule NativeTcpReuseaddr do
  def main do
    for first <- [:absent, false, true], second <- [:absent, false, true] do
      IO.inspect({first, second, restart(first, second)})
    end

    IO.inspect({:last_wins, restart(true, :then_true), restart(true, :then_false)})

    {:ok, listener} = listen(0, true)
    {:ok, port} = :inet.port(listener)
    {:error, reason} = listen(port, true)
    IO.inspect({:still_listening, reason})
    :ok = :gen_tcp.close(listener)
  end

  # OTP exits with :badarg.
  def not_boolean, do: :gen_tcp.listen(0, [:binary, active: false, reuseaddr: :yes])

  # Restarts a server while its last connection still holds the port, in the
  # TIME_WAIT state of the side that closed first.
  defp restart(first, second) do
    {:ok, listener} = listen(0, first)
    {:ok, port} = :inet.port(listener)
    ip = {127, 0, 0, 1}
    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 500)
    :ok = :gen_tcp.close(server)
    {:error, :closed} = :gen_tcp.recv(client, 0, 500)
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(listener)
    restarted(listen(port, second), port)
  end

  defp restarted({:ok, listener}, port) do
    {:ok, ^port} = :inet.port(listener)
    :gen_tcp.close(listener)
  end

  defp restarted({:error, reason}, _port), do: reason

  defp listen(port, :absent),
    do: :gen_tcp.listen(port, [:binary, active: false, packet: :raw, ip: {127, 0, 0, 1}])

  defp listen(port, false),
    do: :gen_tcp.listen(port, [:binary, active: false, ip: {127, 0, 0, 1}, reuseaddr: false])

  defp listen(port, true),
    do: :gen_tcp.listen(port, [:binary, active: false, ip: {127, 0, 0, 1}, reuseaddr: true])

  defp listen(port, :then_true) do
    :gen_tcp.listen(port, [
      :binary,
      active: false,
      reuseaddr: false,
      ip: {127, 0, 0, 1},
      reuseaddr: true
    ])
  end

  defp listen(port, :then_false) do
    :gen_tcp.listen(port, [
      :binary,
      active: false,
      reuseaddr: true,
      ip: {127, 0, 0, 1},
      reuseaddr: false
    ])
  end
end
