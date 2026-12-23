defmodule NativeResetRace do
  # The peer resets a connection that still has data to send, right after the socket
  # became active. Its owner has to see the error and then the end, each time. The
  # kernel can report the reset to the reader and to the queued send at about the same
  # time, so a mistake shows only in a few of many connections.
  def main do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: {127, 0, 0, 1}])
    {:ok, port} = :inet.port(listener)
    data = :binary.copy("x", 4_000_000)

    seen = for _ <- 1..1000, do: reset_one(listener, port, data)
    IO.puts(inspect(Enum.uniq(seen)))
    :gen_tcp.close(listener)
  end

  defp reset_one(listener, port, data) do
    {:ok, client} = :gen_tcp.connect({127, 0, 0, 1}, port, [:binary, active: false])
    :ok = :inet.setopts(client, show_econnreset: true)
    {:ok, peer} = :gen_tcp.accept(listener, 10_000)
    :ok = :gen_tcp.send(client, data)
    :ok = :inet.setopts(client, active: true)
    :ok = :inet.setopts(peer, linger: {true, 0})
    :ok = :gen_tcp.close(peer)
    seen = messages(client)
    :gen_tcp.close(client)
    seen
  end

  defp messages(client) do
    receive do
      {:tcp_error, ^client, reason} -> [reason | messages(client)]
      {:tcp_closed, ^client} -> [:closed]
    after
      10_000 -> [:nothing]
    end
  end
end
