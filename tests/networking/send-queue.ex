# Sends that the system does not take at once, because the peer does not read. As
# in OTP, the first of them returns and its bytes go out later.
defmodule NativeSendQueue do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 20_000
  # More than the system takes for a peer that does not read.
  @size 20_000_000

  def main do
    first_sends()
    others_wait()
    timeouts(0)
    timeouts(50)
    timeouts_that_close()
    after_a_timeout()
    order()
    closes()
    lingering()
    stalled()
    owner_exits()
    shuts_down()
    sends_after_shutdown()
    resets()
    waiting_at_a_reset()
    peer_finishes()
    files()
  end

  # The program ends only once the system has everything. The check reads it.
  def ends do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    IO.puts(Integer.to_string(port))
    {:ok, socket} = :gen_tcp.accept(listener, @timeout)
    IO.inspect(:gen_tcp.send(socket, big()))
  end

  defp big, do: :binary.copy("x", @size)

  # It waits for nothing, whatever the timeout is.
  defp first_sends do
    IO.puts("first sends")

    for timeout <- [:infinity, 0, 50] do
      {client, accepted} = pair()
      if timeout != :infinity, do: :ok = set_timeout(client, timeout), else: nil
      IO.inspect(:gen_tcp.send(client, big()))
      IO.inspect(state(client))
      {:ok, data} = :gen_tcp.recv(accepted, @size, @timeout)
      IO.inspect(data == big())
      until(fn -> pending(client) == 0 end)
      IO.inspect(state(client))
    end
  end

  # The one that adds to it waits, and later ones do not even count.
  defp others_wait do
    IO.puts("others wait")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())
    {_sender, second} = spawn_monitor(fn -> :ok = :gen_tcp.send(client, "second") end)
    until(fn -> elem(state(client), 1) == 2 end)
    {_sender, third} = spawn_monitor(fn -> :ok = :gen_tcp.send(client, "") end)
    receive(after: (50 -> :ok))
    IO.inspect(state(client))
    {:ok, data} = :gen_tcp.recv(accepted, @size + 6, @timeout)
    IO.inspect(binary_part(data, @size, 6))
    await(second)
    await(third)
    IO.inspect(state(client))
  end

  # What a sender adds goes out even if it does not wait for that.
  defp timeouts(timeout) do
    IO.puts("timeouts")
    {client, accepted} = pair()
    :ok = set_timeout(client, timeout)
    :ok = :gen_tcp.send(client, big())
    for data <- ["one", "", "three"], do: IO.inspect(:gen_tcp.send(client, data))
    IO.inspect(state(client))
    {:ok, data} = :gen_tcp.recv(accepted, @size + 8, @timeout)
    IO.inspect(binary_part(data, @size, 8))
  end

  defp timeouts_that_close do
    IO.puts("timeouts that close")

    for active <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(client, send_timeout: 50, send_timeout_close: true, active: active)
      :ok = :gen_tcp.send(client, big())
      IO.inspect(:gen_tcp.send(client, "more"))
      IO.inspect(messages(client))
      ended(client)
      IO.inspect(rest(accepted, 0) < @size)
    end
  end

  defp after_a_timeout do
    IO.puts("after a timeout")
    {client, accepted} = pair()
    :ok = set_timeout(client, 20)
    :ok = :gen_tcp.send(client, big())
    IO.inspect(:gen_tcp.send(client, "late"))
    {:ok, _data} = :gen_tcp.recv(accepted, @size + 4, @timeout)
    until(fn -> pending(client) == 0 end)
    IO.inspect(:gen_tcp.send(client, "again"))
    IO.inspect(:gen_tcp.recv(accepted, 5, @timeout))
  end

  # Packets of many sizes and processes, each whole and in the order of its
  # sender.
  defp order do
    IO.puts("order")
    {client, accepted} = pair()
    :ok = :inet.setopts(client, packet: 4)
    :ok = :inet.setopts(accepted, packet: 4)

    senders =
      for number <- 1..6 do
        {_sender, down} =
          spawn_monitor(fn ->
            for round <- 1..60 do
              size = rem(number * round * 7_919, 60_000)
              :ok = :gen_tcp.send(client, <<number, round>> <> :binary.copy(<<number>>, size))
            end
          end)

        down
      end

    receive(after: (50 -> :ok))

    rounds =
      Enum.reduce(1..360, %{}, fn _packet, rounds ->
        {:ok, <<number, round, rest::binary>>} = :gen_tcp.recv(accepted, 0, @timeout)
        true = rest == :binary.copy(<<number>>, rem(number * round * 7_919, 60_000))
        ^round = Map.get(rounds, number, 0) + 1
        Map.put(rounds, number, round)
      end)

    IO.inspect(rounds)
    for down <- senders, do: await(down)
  end

  # A close waits for what is left, and others may use the socket meanwhile.
  defp closes do
    IO.puts("closes")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())
    {_reader, down} = reader(accepted, 100, @size)
    {_other, other} = spawn_monitor(fn -> IO.inspect(elem(:inet.port(client), 0)) end)
    await(other)
    result = :gen_tcp.close(client)
    await(down)
    IO.inspect({result, :inet.port(client)})
  end

  defp lingering do
    IO.puts("lingering")
    # Without the time to wait, nothing more goes out, and the peer gets little of
    # what already has.
    {client, accepted} = pair()
    :ok = :inet.setopts(client, linger: {true, 0})
    :ok = :gen_tcp.send(client, big())
    IO.inspect(:gen_tcp.close(client))
    IO.inspect(rest(accepted, 0) < div(@size, 2))
    # A close that has waited long enough leaves the rest to the background.
    {client, accepted} = pair()
    :ok = :inet.setopts(client, linger: {true, 1})
    :ok = :gen_tcp.send(client, big())
    IO.inspect(:gen_tcp.close(client))
    IO.inspect(:gen_tcp.send(client, "late"))
    IO.inspect(rest(accepted, 0))
  end

  # A peer that takes nothing at all delays a close by five seconds.
  defp stalled do
    IO.puts("stalled")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())
    main = self()

    {_closer, down} =
      spawn_monitor(fn ->
        :ok = :gen_tcp.close(client)
        send(main, :closed)
      end)

    receive do
      :closed -> IO.puts("too early")
    after
      3_000 -> IO.inspect(state(client))
    end

    receive(do: (:closed -> IO.inspect(:gen_tcp.send(client, "late"))))
    await(down)
    IO.inspect(rest(accepted, 0))
  end

  # What a process has sent goes out after its end.
  defp owner_exits do
    IO.puts("owner exits")

    for reason <- [:normal, :kill] do
      {client, accepted} = pair()

      {owner, down} =
        spawn_monitor(fn ->
          receive(do: (:go -> :ok))
          :ok = :gen_tcp.send(client, big())
          if reason == :kill, do: receive(do: (:never -> :ok)), else: :ok
        end)

      :ok = :gen_tcp.controlling_process(client, owner)
      send(owner, :go)
      until(fn -> elem(state(client), 1) == 1 or not Process.alive?(owner) end)
      if reason == :kill, do: Process.exit(owner, :kill), else: true
      receive(do: ({:DOWN, ^down, :process, _process, _reason} -> :ok))
      IO.inspect(rest(accepted, 0) == @size)
    end
  end

  # The end comes after what is left.
  defp shuts_down do
    IO.puts("shuts down")

    for mode <- [:write, :read_write] do
      {client, accepted} = pair()
      :ok = :gen_tcp.send(client, big())
      IO.inspect(shutdown(client, mode))
      IO.inspect(shutdown(client, mode))
      IO.inspect(rest(accepted, 0) == @size)
      ended(client)
    end

    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())
    IO.inspect(:gen_tcp.shutdown(client, :read))
    :ok = :gen_tcp.close(accepted)
  end

  # That loses what is left.
  defp sends_after_shutdown do
    IO.puts("sends after shutdown")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())
    :ok = :gen_tcp.shutdown(client, :write)
    ended(client)
    IO.inspect(rest(accepted, 0) < @size)
  end

  # The next call hears of it, or the owner of an active socket.
  defp resets do
    IO.puts("resets")

    for shows <- [false, true], active <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(client, show_econnreset: shows, active: active)
      :ok = :gen_tcp.send(client, big())
      :ok = :inet.setopts(accepted, linger: {true, 0})
      :ok = :gen_tcp.close(accepted)
      if active, do: IO.inspect(end_messages(client)), else: until(fn -> not left?(client) end)
      ended(client)
    end
  end

  # So does a sender that waits, and then not the next one, nor one that could
  # not even add to what is left.
  defp waiting_at_a_reset do
    IO.puts("waiting at a reset")

    for shows <- [false, true] do
      {client, accepted} = pair()
      :ok = :inet.setopts(client, show_econnreset: shows)
      :ok = :gen_tcp.send(client, big())

      {_sender, down} =
        spawn_monitor(fn ->
          IO.inspect(:gen_tcp.send(client, "second"))
          ended(client)
        end)

      until(fn -> elem(state(client), 1) == 2 end)
      main = self()

      {_sender, third} =
        spawn_monitor(fn -> send(main, {:third, :gen_tcp.send(client, "third")}) end)

      receive(after: (50 -> :ok))
      :ok = :inet.setopts(accepted, linger: {true, 0})
      :ok = :gen_tcp.close(accepted)
      await(down)
      await(third)
      receive(do: ({:third, result} -> IO.inspect({:third, result})))
    end
  end

  # A read that finds the end drops what is left, unless the program keeps the
  # socket.
  defp peer_finishes do
    IO.puts("peer finishes")

    for closes <- [true, false] do
      {client, accepted} = pair()
      :ok = :inet.setopts(client, exit_on_close: closes)
      :ok = :gen_tcp.send(client, big())
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      IO.inspect(state(client))

      if closes do
        IO.inspect(rest(accepted, 0) < @size)
        ended(client)
      else
        {:ok, data} = :gen_tcp.recv(accepted, @size, @timeout)
        IO.inspect(data == big())
      end
    end
  end

  # A file goes out after what is left, and before what comes later.
  defp files do
    IO.puts("files")
    :ok = File.write("send-queue-file", "0123456789")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())

    {_sender, down} =
      spawn_monitor(fn ->
        receive(after: (50 -> :ok))
        :ok = :gen_tcp.send(client, "later")
      end)

    {_reader, read} = reader(accepted, 150, @size + 15)
    result = :file.sendfile("send-queue-file", client)
    await(down)
    await(read)
    IO.inspect(result)
    # It goes out even after a shutdown that still has to wait.
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, big())
    :ok = :gen_tcp.shutdown(client, :write)
    {_reader, read} = reader(accepted, 50, @size + 10)
    result = :file.sendfile("send-queue-file", client)
    await(read)
    IO.inspect(result)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    :ok = File.rm("send-queue-file")
  end

  defp reader(socket, delay, size) do
    {reader, down} =
      spawn_monitor(fn ->
        receive(do: (:go -> :ok))
        receive(after: (delay -> :ok))
        {:ok, data} = :gen_tcp.recv(socket, size, @timeout)
        true = binary_part(data, 0, @size) == big()
        IO.inspect({:read, binary_part(data, @size, size - @size)})
      end)

    :ok = :gen_tcp.controlling_process(socket, reader)
    send(reader, :go)

    {reader, down}
  end

  # What is left to do on a connection that has ended.
  defp ended(socket) do
    for _time <- 1..2, do: IO.inspect(:gen_tcp.send(socket, "late"))
    for _time <- 1..2, do: IO.inspect(:gen_tcp.recv(socket, 0, @timeout))
  end

  # How much it has sent, in how many sends, and whether some of that is left.
  defp state(socket) do
    case :inet.getstat(socket, [:send_oct, :send_cnt, :send_pend]) do
      {:ok, [send_oct: bytes, send_cnt: count, send_pend: left]} -> {bytes, count, left > 0}
      _ -> {0, 0, false}
    end
  end

  defp pending(socket) do
    {:ok, [send_pend: left]} = :inet.getstat(socket, [:send_pend])
    left
  end

  defp set_timeout(socket, 0), do: :inet.setopts(socket, send_timeout: 0)
  defp set_timeout(socket, 20), do: :inet.setopts(socket, send_timeout: 20)
  defp set_timeout(socket, 50), do: :inet.setopts(socket, send_timeout: 50)

  defp shutdown(socket, :write), do: :gen_tcp.shutdown(socket, :write)
  defp shutdown(socket, :read_write), do: :gen_tcp.shutdown(socket, :read_write)

  # How much there is until the end, all of it from the large sends.
  defp rest(socket, size) do
    case :gen_tcp.recv(socket, 0, @timeout) do
      {:ok, data} ->
        true = data == :binary.copy("x", byte_size(data))
        rest(socket, size + byte_size(data))

      _ ->
        size
    end
  end

  defp left?(socket), do: elem(state(socket), 2)

  # Those until the one that says that the connection is closed.
  defp end_messages(socket) do
    receive do
      {:tcp_error, ^socket, reason} -> [reason | end_messages(socket)]
      {:tcp_closed, ^socket} -> [:tcp_closed]
    end
  end

  defp messages(socket) do
    receive do
      {:tcp_error, ^socket, reason} -> [reason | messages(socket)]
      {:tcp_closed, ^socket} -> [:tcp_closed | messages(socket)]
    after
      0 -> []
    end
  end

  defp await(down) do
    receive do
      {:DOWN, ^down, :process, _process, reason} -> :normal = reason
    end
  end

  defp until(condition) do
    if condition.() do
      :ok
    else
      receive(after: (1 -> until(condition)))
    end
  end

  defp pair do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {client, accepted}
  end
end
