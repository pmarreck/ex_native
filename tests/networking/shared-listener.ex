defmodule NativeSharedTcpListener do
  def unrelated, do: IO.puts("no sockets")

  def main do
    ip = {127, 0, 0, 1}
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, packet: :raw, ip: ip])
    {:ok, port} = :inet.port(listener)
    owner = self()

    worker =
      spawn(fn ->
        send(owner, :accepting)
        {:ok, server} = :gen_tcp.accept(listener, :infinity)
        {:ok, "ping"} = :gen_tcp.recv(server, 4, :infinity)
        :ok = :gen_tcp.send(server, "pong")
        send(owner, :worker_served)

        receive do
          :finish -> :ok
        after
          2_000 -> raise "listener owner did not release worker"
        end
      end)

    ref = Process.monitor(worker)

    receive do
      :accepting -> :ok
    after
      2_000 -> raise "worker did not begin accepting"
    end

    spawn(fn -> send(owner, :scheduler_responsive) end)

    receive do
      :scheduler_responsive -> IO.puts("another actor ran while accept was pending")
    after
      2_000 -> raise "socket wait prevented another actor from running"
    end

    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    :ok = :gen_tcp.send(client, "ping")
    {:ok, "pong"} = :gen_tcp.recv(client, 4, 500)
    IO.puts("worker served a connection accepted from a shared listener")

    receive do
      :worker_served -> :ok
    after
      2_000 -> raise "accepted socket worker did not finish"
    end

    send(worker, :finish)

    receive do
      {:DOWN, ^ref, :process, ^worker, :normal} -> :ok
    after
      2_000 -> raise "worker did not exit normally"
    end

    {:error, :closed} = :gen_tcp.recv(client, 0, 500)
    IO.puts("accepted socket closed when its worker exited")
    :ok = :gen_tcp.close(client)

    {:ok, ^port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false, packet: :raw], 500)
    {:ok, server} = :gen_tcp.accept(listener, 500)
    :ok = :gen_tcp.close(client)
    :ok = :gen_tcp.close(server)
    IO.puts("listener accepted another connection after the worker exited")
    :ok = :gen_tcp.close(listener)
  end
end
