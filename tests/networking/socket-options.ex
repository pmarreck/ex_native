# The options of TCP and UDP sockets: those a call makes a socket with, and
# those that inet.setopts/2 and inet.getopts/2 change and read later.
defmodule NativeSocketOptions do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000

  def main do
    defaults()
    given()
    IO.puts("listener")
    changes(elem(connection(), 0))
    IO.puts("client")
    changes(elem(connection(), 1))
    IO.puts("accepted")
    changes(elem(connection(), 2))
    IO.puts("datagrams")
    changes(datagram_socket())
    values()
    timeouts()
    inheritance()
    any_process()
    lookups()
    either_kind()
    after_peer_closed()
    closed()
    send_timeout()
    send_timeout_close()
  end

  # Diagnosed for an active mode.
  def active_later(socket), do: :inet.setopts(socket, nodelay: true, active: :once)
  def active_later, do: active_later(datagram_socket())
  def active_listener, do: :gen_tcp.listen(0, [:binary, active: true])
  def active_client, do: :gen_tcp.connect(@ip, 1, [:binary, active: 10])
  def active_datagrams, do: :gen_udp.open(0, [:binary, active: :once])
  # Diagnosed for the options.
  def negative_timeout, do: :gen_tcp.listen(0, [:binary, active: false, send_timeout: -1])
  def set_priority, do: :inet.setopts(datagram_socket(), priority: 1)
  def get_priority, do: :inet.getopts(datagram_socket(), [:active, :priority])
  def not_a_socket, do: :inet.getopts(:socket, [:active])

  defp defaults do
    IO.puts("defaults")
    {listener, client, accepted} = connection()
    show(listener)
    show(client)
    show(accepted)
    show(datagram_socket())
    {:ok, reused} = :gen_udp.open(0, mode: :binary, active: false, reuseaddr: true)
    show(reused)
  end

  defp given do
    IO.puts("listen and connect")

    {:ok, listener} =
      :gen_tcp.listen(0, [
        {:mode, :binary},
        {:active, false},
        {:ip, @ip},
        {:nodelay, true},
        {:keepalive, true},
        {:reuseaddr, true},
        {:send_timeout, 30_000},
        {:send_timeout_close, true}
      ])

    {:ok, port} = :inet.port(listener)

    {:ok, client} =
      :gen_tcp.connect(
        @ip,
        port,
        [
          :binary,
          active: false,
          nodelay: true,
          keepalive: true,
          reuseaddr: true,
          send_timeout: 15_000,
          send_timeout_close: true
        ],
        @timeout
      )

    show(listener)
    show(client)
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    show(accepted)
    IO.inspect(:gen_tcp.send(accepted, "within the timeout"))
    IO.inspect(:gen_tcp.recv(client, 18, @timeout))

    # The last of several stays.
    {:ok, listener} =
      :gen_tcp.listen(0, [
        :binary,
        active: false,
        nodelay: false,
        nodelay: true,
        keepalive: true,
        keepalive: false,
        send_timeout: 1,
        send_timeout: 2,
        send_timeout_close: true,
        send_timeout_close: false
      ])

    show(listener)
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, send_timeout: :infinity])
    show(listener)
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, send_timeout: 5_000_000_000])
    show(listener)
  end

  defp changes(socket) do
    IO.inspect(
      :inet.setopts(socket,
        nodelay: true,
        keepalive: true,
        reuseaddr: true,
        send_timeout: 1500,
        send_timeout_close: true,
        active: false
      )
    )

    show(socket)
    IO.inspect(:inet.setopts(socket, nodelay: false, send_timeout: :infinity))
    show(socket)
    IO.inspect(:inet.setopts(socket, keepalive: false, reuseaddr: false))

    IO.inspect(
      :inet.getopts(socket, [
        :send_timeout_close,
        :send_timeout,
        :reuseaddr,
        :keepalive,
        :nodelay,
        :mode,
        :active
      ])
    )

    # The first of several stays.
    IO.inspect(:inet.setopts(socket, keepalive: true, keepalive: false))
    IO.inspect(:inet.setopts(socket, send_timeout: 1, send_timeout: 2))
    IO.inspect(:inet.getopts(socket, [:keepalive, :send_timeout, :keepalive]))
    IO.inspect(:inet.setopts(socket, []))
    IO.inspect(:inet.getopts(socket, []))
    IO.inspect(:inet.setopts(socket, [:binary, {:mode, :binary}, {:keepalive, false}]))
    # An option that OTP does not know, or a value that it refuses, leaves the
    # others alone.
    IO.inspect(:inet.setopts(socket, keepalive: true, no_delay: true))
    IO.inspect(:inet.setopts(socket, no_delay: true, keepalive: true))
    IO.inspect(:inet.setopts(socket, keepalive: true, nodelay: :yes))
    IO.inspect(:inet.getopts(socket, [:keepalive]))
    IO.inspect(:inet.getopts(socket, [:keepalive, :no_delay]))
    IO.inspect(:inet.getopts(socket, [:binary]))
  end

  defp values do
    IO.puts("values")
    {_listener, socket, _accepted} = connection()

    for flag <- [true, false, :maybe, nil] do
      IO.inspect({
        flag,
        :inet.setopts(socket, nodelay: flag),
        :inet.setopts(socket, keepalive: flag),
        :inet.setopts(socket, reuseaddr: flag),
        :inet.setopts(socket, send_timeout_close: flag),
        :inet.getopts(socket, [:nodelay, :keepalive, :reuseaddr, :send_timeout_close])
      })
    end

    for value <- [true, 1, 1.0, "true", {true, 1}, [true]] do
      IO.inspect({value, :inet.setopts(socket, nodelay: value)})
    end

    for value <- [5, :infinity, -1, :soon, nil, 7.0, "8", [9]] do
      set = :inet.setopts(socket, send_timeout: value)
      IO.inspect({value, set, :inet.getopts(socket, [:send_timeout])})
    end
  end

  # OTP keeps the low 32 bits, and -1 stands for no timeout.
  defp timeouts do
    IO.puts("timeouts")
    {_listener, socket, _accepted} = connection()

    for timeout <- [
          0,
          2_147_483_647,
          2_147_483_648,
          4_294_967_294,
          4_294_967_295,
          4_294_967_296,
          4_294_967_301,
          9_223_372_036_854_775_807,
          -9_223_372_036_854_775_808,
          18_446_744_073_709_551_615,
          99_999_999_999_999_999_999_999,
          -99_999_999_999_999_999_999_999
        ] do
      set = :inet.setopts(socket, send_timeout: timeout)
      IO.inspect({timeout, set, :inet.getopts(socket, [:send_timeout])})
    end
  end

  # An accepted socket starts with the options that its listener has when it
  # takes the connection.
  defp inheritance do
    IO.puts("inheritance")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, first} = :gen_tcp.connect(@ip, port, [:binary, active: false])

    :ok =
      :inet.setopts(listener,
        nodelay: true,
        keepalive: true,
        send_timeout: 7,
        send_timeout_close: true
      )

    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    show(accepted)
    :ok = :inet.setopts(listener, nodelay: false, send_timeout: 8)
    show(accepted)
    :ok = :inet.setopts(accepted, keepalive: false, send_timeout_close: false)
    show(accepted)
    show(listener)
    show(first)

    # With no time to wait, a new socket can still send what fits.
    :ok = :inet.setopts(listener, send_timeout: 0)

    sent =
      for _connection <- 1..20 do
        {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
        {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
        sent = :gen_tcp.send(accepted, "at once")
        {sent, :gen_tcp.recv(client, 7, @timeout)}
      end

    IO.inspect(Enum.uniq(sent))
  end

  defp any_process do
    IO.puts("any process")
    socket = datagram_socket()

    {process, down} =
      spawn_monitor(fn ->
        IO.inspect(:inet.setopts(socket, keepalive: true))
        IO.inspect(:inet.getopts(socket, [:keepalive]))
      end)

    receive do
      {:DOWN, ^down, :process, ^process, :normal} -> :ok
    end

    IO.inspect(:inet.getopts(socket, [:keepalive]))
  end

  # What a program does with the options that it reads.
  defp lookups do
    IO.puts("lookups")
    {_listener, client, _accepted} = connection()
    :ok = :inet.setopts(client, nodelay: true, send_timeout: 250)
    {:ok, [nodelay: nodelay]} = :inet.getopts(client, [:nodelay])
    IO.inspect(nodelay)
    {:ok, [mode: mode, send_timeout: timeout]} = :inet.getopts(client, [:mode, :send_timeout])
    IO.inspect({mode, timeout})
    {:ok, options} = :inet.getopts(client, [:nodelay, :keepalive, :send_timeout])
    IO.inspect(Keyword.get(options, :nodelay))
    IO.inspect(Keyword.get(options, :send_timeout))
    IO.inspect(length(options))
    for {name, value} <- options, do: IO.puts("#{name} is #{inspect(value)}")
  end

  defp either_kind do
    IO.puts("either kind")
    {_listener, client, _accepted} = connection()
    datagrams = datagram_socket()

    for kind <- [:tcp, :udp] do
      socket = if kind == :tcp, do: client, else: datagrams
      set = :inet.setopts(socket, keepalive: true, send_timeout: 3)
      IO.inspect({kind, set, :inet.getopts(socket, [:nodelay, :keepalive, :send_timeout])})
    end
  end

  # The end of a connection leaves only the options that OTP itself keeps.
  defp after_peer_closed do
    IO.puts("after the peer closed")
    {_listener, client, accepted} = connection()
    :ok = :gen_tcp.close(client)
    IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    show(accepted)
    IO.inspect(:inet.setopts(accepted, nodelay: true, send_timeout: 5))
    IO.inspect(:inet.setopts(accepted, nodelay: :yes))
    show(accepted)
  end

  defp closed do
    IO.puts("closed")
    {listener, client, _accepted} = connection()
    datagrams = datagram_socket()
    :ok = :gen_tcp.close(listener)
    :ok = :gen_tcp.close(client)
    :ok = :gen_udp.close(datagrams)

    for socket <- [listener, client] do
      IO.inspect(:inet.setopts(socket, nodelay: true, active: false))
      IO.inspect(:inet.setopts(socket, []))
      IO.inspect(:inet.getopts(socket, []))
      show(socket)
    end

    IO.inspect(:inet.setopts(datagrams, reuseaddr: true))
    IO.inspect(:inet.getopts(datagrams, [:active, :no_delay]))
    show(datagrams)
  end

  # A peer that does not read makes sends time out. Their bytes still go out,
  # once and in order.
  defp send_timeout do
    IO.puts("send timeout")
    data = :binary.copy("0123456789abcdef", 65_536)

    for timeout <- [0, 20] do
      {_listener, client, accepted} = connection()
      :ok = :inet.setopts(client, send_timeout: timeout)
      sent = sends_until_timeout(client, data)
      IO.inspect(:gen_tcp.send(client, "more"))
      IO.inspect(:gen_tcp.send(client, ["and ", "more"]))
      IO.inspect(:gen_tcp.recv(client, 0, 0))
      :ok = :inet.setopts(client, send_timeout: :infinity)

      # Reads while another process waits for its turn to send.
      {process, down} =
        spawn_monitor(fn ->
          sent = :gen_tcp.send(client, "last")
          receive(do: (:received -> IO.inspect(sent)))
        end)

      IO.inspect(received?(accepted, data, sent))
      IO.inspect(:gen_tcp.recv(accepted, 16, @timeout))
      send(process, :received)

      receive do
        {:DOWN, ^down, :process, ^process, :normal} -> :ok
      end

      IO.inspect(:gen_tcp.recv(accepted, 0, 0))
      IO.inspect(:gen_tcp.send(client, "open"))
      IO.inspect(:gen_tcp.recv(accepted, 4, @timeout))
      :ok = :gen_tcp.close(client)
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
    end
  end

  # As above, but the first timeout that is not zero ends the connection.
  defp send_timeout_close do
    IO.puts("send timeout that closes")
    data = :binary.copy("0123456789abcdef", 65_536)
    {_listener, client, accepted} = connection()
    :ok = :inet.setopts(client, send_timeout: 0, send_timeout_close: true)
    IO.inspect(is_integer(sends_until_timeout(client, data)))
    IO.inspect(match?({:ok, _port}, :inet.port(client)))
    :ok = :inet.setopts(client, send_timeout: 20)
    IO.inspect(is_integer(sends_until_timeout(client, data)))
    IO.inspect(:inet.port(client))
    IO.inspect(:gen_tcp.send(client, "more"))
    IO.inspect(:gen_tcp.recv(client, 0, @timeout))
    show(client)
    IO.inspect(ends?(accepted))
    IO.inspect(:gen_tcp.close(client))
    IO.inspect(:inet.getopts(client, [:active]))
  end

  # The number of the send that timed out.
  defp sends_until_timeout(socket, data) do
    Enum.find(1..1_000, 0, fn _number -> :gen_tcp.send(socket, data) == {:error, :timeout} end)
  end

  defp received?(_socket, _data, 0), do: true

  defp received?(socket, data, left) do
    {:ok, received} = :gen_tcp.recv(socket, byte_size(data), @timeout)
    received == data and received?(socket, data, left - 1)
  end

  # Whether the peer closed the connection after what it had sent.
  defp ends?(socket) do
    Enum.any?(1..1_000_000, fn _number ->
      :gen_tcp.recv(socket, 0, @timeout) == {:error, :closed}
    end)
  end

  defp show(socket) do
    IO.inspect(
      :inet.getopts(socket, [
        :active,
        :mode,
        :nodelay,
        :keepalive,
        :reuseaddr,
        :send_timeout,
        :send_timeout_close
      ])
    )
  end

  defp connection do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(@ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {listener, client, accepted}
  end

  defp datagram_socket do
    {:ok, socket} = :gen_udp.open(0, [:binary, active: false])
    socket
  end
end
