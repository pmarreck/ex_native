defmodule NativeSharedUdp do
  def main do
    observer = self()

    owner =
      spawn(fn ->
        {:ok, socket} = :gen_udp.open(0, [:binary, active: false, ip: {127, 0, 0, 1}])
        send(observer, {:socket, socket})

        receive do
          :finish -> :ok
        after
          2_000 -> raise "UDP owner did not receive its finish message"
        end
      end)

    ref = Process.monitor(owner)

    receive do
      {:socket, socket} -> watch_receiver(observer, owner, ref, socket)
    after
      2_000 -> raise "UDP owner did not send its socket"
    end
  end

  defp watch_receiver(observer, owner, ref, socket) do
    spawn(fn ->
      send(observer, :waiting)
      send(observer, {:receive_result, :gen_udp.recv(socket, 0, :infinity)})
    end)

    receive do
      :waiting -> :ok
    after
      2_000 -> raise "UDP receiver did not start"
    end

    send(owner, :finish)

    receive do
      {:DOWN, ^ref, :process, ^owner, :normal} -> :ok
    after
      2_000 -> raise "UDP owner did not stop"
    end

    receive do
      {:receive_result, {:error, :closed}} -> IO.puts("owner exit closed its UDP socket")
    after
      2_000 -> raise "shared UDP socket stayed open after owner exit"
    end

    IO.inspect(:inet.port(socket))
    IO.inspect(:gen_udp.close(socket))
  end
end
