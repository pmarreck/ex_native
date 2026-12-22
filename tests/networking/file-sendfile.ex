# Files that TCP sockets send with :file.sendfile/2 and :file.sendfile/5.
defmodule NativeFileSendfile do
  @ip {127, 0, 0, 1}
  @ip6 {0, 0, 0, 0, 0, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000
  @digits "file-sendfile-digits"
  @empty "file-sendfile-empty"
  @large "file-sendfile-large"
  @directory "file-sendfile-directory"
  @missing "file-sendfile-missing"
  @large_size 3_000_000

  def main do
    :ok = File.write(@digits, "0123456789")
    :ok = File.write(@empty, "")
    :ok = File.write(@large, large())
    :ok = File.mkdir(@directory)
    # The compiler does not settle the messages of a program that prints before
    # it opens a file that is not raw.
    other_devices()
    named()
    names()
    parts()
    numbers()
    options()
    handles()
    wrong_owners()
    write_only()

    sockets()
    framing()
    statistics()
    large_files()
    waiting()
    turns()
    shut_down()
    reset()
    finished()
    active()
    closed_while_sending()
    changed_while_sending()
    killed()
    server()
    for path <- [@digits, @empty, @large], do: :ok = File.rm(path)
    :ok = File.rmdir(@directory)
  end

  # Diagnosed for the target or the argument.
  def not_a_socket, do: :file.sendfile(@digits, :socket)

  # A program that sends files by name alone needs no handles.
  def name_only do
    {:ok, socket} = :gen_tcp.connect(@ip, 1, [:binary, active: false])
    :file.sendfile(@digits, socket)
  end

  defp large, do: :binary.copy("0123456789abcdef\n", div(@large_size, 17))

  defp named do
    IO.puts("named")

    for ip <- [@ip, @ip6], path <- [@digits, @empty] do
      {client, accepted} = pair(ip)
      IO.inspect(:file.sendfile(path, client))
      :ok = :gen_tcp.send(client, "after")
      :ok = :gen_tcp.close(client)
      IO.inspect(read_all(accepted, ""))
    end

    # The connection goes on after a file that it cannot find.
    {client, accepted} = pair()
    for path <- [@missing, @directory, ""], do: IO.inspect(:file.sendfile(path, client))
    IO.inspect(:file.sendfile(@digits <> "/below", client))
    IO.inspect(:file.sendfile(@digits, client))
    IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
  end

  # OTP takes a string, a charlist of any depth and an atom.
  defp names do
    IO.puts("names")
    {client, accepted} = pair()
    IO.inspect(:file.sendfile(String.to_charlist(@digits), client))
    IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
    IO.inspect(:file.sendfile([~c"file-", [?s, ~c"endfile"], ~c"-digits"], client))
    IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
    IO.inspect(:file.sendfile(:"file-sendfile-digits", client))
    IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
    IO.inspect(:file.sendfile(:missing_file, client))
    IO.inspect(:file.sendfile(~c"no-such-\u{1F600}", client))
    IO.inspect(:file.sendfile([], client))
    IO.inspect(:file.sendfile("nul\0byte", client))
    IO.inspect(:file.sendfile(~c"nul\0byte", client))
    IO.inspect(:file.sendfile([0x110000], client))
    IO.inspect(:file.sendfile([-1], client))
    IO.inspect(:file.sendfile(["file-sendfile", ?-, "digits"], client))
    IO.inspect(:file.sendfile(5, client))
    IO.inspect(:file.sendfile({@digits}, client))
    IO.inspect(:file.sendfile(1.5, client))
    IO.inspect(:gen_tcp.recv(accepted, 0, 0))
  end

  # The position of the file stays, and does not matter.
  defp parts do
    IO.puts("parts")
    {client, accepted} = pair()
    {:ok, file} = :file.open(@digits, [:read, :raw, :binary])
    IO.inspect(:file.read(file, 3))

    for {offset, bytes} <- [
          {0, 0},
          {0, 10},
          {0, 99},
          {3, 0},
          {3, 4},
          {9, 1},
          {9, 2},
          {10, 0},
          {11, 5},
          {5_000, 0},
          {0, 9_223_372_036_854_775_807}
        ] do
      {:ok, sent} = :file.sendfile(file, client, offset, bytes, [])
      IO.inspect({offset, bytes, sent, received(accepted, sent), :file.position(file, :cur)})
    end

    IO.inspect(:file.read(file, 3))
    IO.inspect(:gen_tcp.recv(accepted, 0, 0))
    IO.inspect(:file.close(file))
  end

  # OTP refuses these without an end to the connection.
  defp numbers do
    IO.puts("numbers")
    {client, accepted} = pair()
    {:ok, file} = :file.open(@digits, [:read, :raw, :binary])

    for {offset, bytes} <- [
          {-1, 0},
          {0, -1},
          {-1, -1},
          {-5, 3},
          {9_223_372_036_854_775_808, 0},
          {0, 9_223_372_036_854_775_808},
          {-9_223_372_036_854_775_809, 0}
        ] do
      IO.inspect({offset, bytes, :file.sendfile(file, client, offset, bytes, [])})
    end

    IO.inspect(:file.sendfile(file, client, 1.0, 0, []))
    IO.inspect(:file.sendfile(file, client, 0, :all, []))
    IO.inspect(:file.sendfile(file, client, nil, nil, chunk_size: :none))
    IO.inspect(:file.sendfile(file, client, 7, 0, []))
    IO.inspect(:gen_tcp.recv(accepted, 3, @timeout))
  end

  # The size of a chunk only has to be an integer.
  defp options do
    IO.puts("options")
    {client, accepted} = pair()
    {:ok, file} = :file.open(@digits, [:read, :raw, :binary])
    send = fn result -> IO.inspect({result, received_now(accepted)}) end
    send.(:file.sendfile(file, client, 0, 0, chunk_size: 3))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: 0))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: -5))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: 1_000_000_000_000_000_000_000))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: :some))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: 1.5))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: nil))
    send.(:file.sendfile(file, client, 0, 0, [:chunk_size]))
    send.(:file.sendfile(file, client, 0, 0, other: 1))
    send.(:file.sendfile(file, client, 0, 0, [:other, 5]))
    send.(:file.sendfile(file, client, 0, 0, [{:chunk_size}, {:chunk_size, :some}]))
    send.(:file.sendfile(file, client, 0, 0, [{:chunk_size, 1, 2}, {:chunk_size, :some}]))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: 3, chunk_size: :some))
    send.(:file.sendfile(file, client, 0, 0, chunk_size: :some, chunk_size: 3))
    send.(:file.sendfile(file, client, 0, 0, [{:chunk_size, 3} | :rest]))
    send.(:file.sendfile(file, client, 0, 0, [:other | :rest]))
    send.(:file.sendfile(file, client, 0, 0, :options))
    send.(:file.sendfile(file, client, 0, 0, nil))
  end

  defp handles do
    IO.puts("handles")

    {:ok, list} = :file.open(@digits, [:read, :raw])
    {:ok, ahead} = :file.open(@digits, [:read, :raw, :binary, :read_ahead])
    {:ok, both} = :file.open(@digits, [:read, :write, :raw, :binary])

    for file <- [ahead, both] do
      {client, accepted} = pair()
      {:ok, "01"} = :file.read(file, 2)
      IO.inspect(:file.sendfile(file, client, 1, 4, []))
      IO.inspect(:gen_tcp.recv(accepted, 4, @timeout))
      IO.inspect(:file.read(file, 2))
      IO.inspect(:file.close(file))
      IO.inspect(:file.sendfile(file, client, 1, 4, []))
      IO.inspect(:file.sendfile(file, client, -1, 4, []))
      IO.inspect(:gen_tcp.send(client, "still open"))
    end

    {client, accepted} = pair()
    IO.inspect(:file.read(list, 2))
    IO.inspect(:file.sendfile(list, client, 5, 0, []))
    IO.inspect(:gen_tcp.recv(accepted, 5, @timeout))
    IO.inspect(:file.read(list, 2))
    # A file that grows, and one that has lost its name.
    {:ok, file} = :file.open("file-sendfile-other", [:read, :write, :raw, :binary])
    IO.inspect(:file.sendfile(file, client, 0, 0, []))
    :ok = :file.write(file, "written")
    IO.inspect(:file.sendfile(file, client, 0, 0, []))
    :ok = File.rm("file-sendfile-other")
    IO.inspect(:file.sendfile(file, client, 2, 0, []))
    IO.inspect(:gen_tcp.recv(accepted, 12, @timeout))
    IO.inspect(:file.position(file, :cur))
  end

  # Only the process that opened the file may send it, and only the owner of the
  # socket may send any.
  defp wrong_owners do
    IO.puts("wrong owners")
    {client, accepted} = pair()
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {:ok, file} = :file.open(@digits, [:read, :raw, :binary])

    in_another(fn ->
      IO.inspect(attempt(fn -> :file.sendfile(file, client, 0, 0, []) end))
      {:ok, own} = :file.open(@digits, [:read, :raw, :binary])
      IO.inspect(:file.sendfile(own, client, 0, 0, []))
      IO.inspect(:file.sendfile(own, client, -1, 0, []))
      IO.inspect(:file.sendfile(own, listener, 0, 0, []))
      IO.inspect(:file.sendfile(@digits, client))
      IO.inspect(:file.sendfile(@missing, client))
    end)

    {owner, down} =
      spawn_monitor(fn ->
        receive(do: (:go -> :ok))
        IO.inspect(:file.sendfile(@digits, client))
      end)

    :ok = :gen_tcp.controlling_process(client, owner)
    IO.inspect(:file.sendfile(@digits, client))
    IO.inspect(:gen_tcp.recv(accepted, 0, 0))
    send(owner, :go)
    await(down)
    IO.inspect(:gen_tcp.recv(accepted, 10, @timeout))
    IO.inspect(:file.sendfile(@digits, client))
  end

  defp attempt(call) do
    call.()
  rescue
    error in ErlangError -> {:raised, error.original}
  end

  # The system finds out only when it sends, and that ends the connection.
  defp write_only do
    IO.puts("write only")

    for active <- [false, true] do
      {client, accepted} = pair()
      {:ok, file} = :file.open("file-sendfile-other", [:write, :raw, :binary])
      :ok = :file.write(file, "written")
      if active, do: :ok = :inet.setopts(client, active: true), else: nil
      IO.inspect(:file.sendfile(file, client, 0, 0, []))
      IO.inspect(:file.position(file, :cur))
      IO.inspect(messages(client))
      ended(client)
      IO.inspect(:gen_tcp.recv(accepted, 0, @timeout))
      :ok = :file.close(file)
      :ok = File.rm("file-sendfile-other")
    end
  end

  # A file that is not raw is a process, and no other term is a file.
  defp other_devices do
    {client, _accepted} = pair()
    {:ok, device} = :file.open(@digits, [:read, :binary])
    IO.inspect(:file.sendfile(device, client, 0, 0, []))
    IO.inspect(:file.sendfile(device, client, :none, 0, :none))
    IO.inspect(:file.sendfile(self(), client, 0, 0, []))
    IO.inspect(:file.sendfile(:standard_io, client, 0, 0, []))
    IO.inspect(:file.sendfile(@digits, client, 0, 0, []))
    IO.inspect(:file.sendfile(nil, client, 0, 0, []))
    :ok = :file.close(device)
  end

  defp sockets do
    IO.puts("sockets")
    {:ok, file} = :file.open(@digits, [:read, :raw, :binary])
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip])
    {closed, _accepted} = pair()
    :ok = :gen_tcp.close(closed)
    {:ok, udp} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    {:ok, closed_udp} = :gen_udp.open(0, [:binary, active: false, ip: @ip])
    :ok = :gen_udp.close(closed_udp)

    for socket <- [listener, closed] do
      IO.inspect(:file.sendfile(@digits, socket))
      IO.inspect(:file.sendfile(@missing, socket))
      IO.inspect(:file.sendfile(file, socket, 0, 0, []))
      IO.inspect(:file.sendfile(file, socket, -1, 0, []))
      IO.inspect(:file.sendfile(file, socket, 0, 0, chunk_size: :some))
    end

    for socket <- [udp, closed_udp] do
      IO.inspect(:file.sendfile(@digits, socket))
      IO.inspect(:file.sendfile(@missing, socket))
      IO.inspect(:file.sendfile(file, socket, 0, 5, []))
      IO.inspect(:file.sendfile(file, socket, -1, 0, []))
    end

    :ok = :file.close(file)

    for socket <- [listener, closed],
        do: IO.inspect(:file.sendfile(file, socket, 0, 0, []))

    IO.inspect(:file.sendfile(file, udp, 0, 0, []))
  end

  # Only the program's own sends get a length before them.
  defp framing do
    IO.puts("framing")

    for width <- [1, 2, 4, :line] do
      {client, accepted} = pair()
      :ok = set_packet(client, width)
      :ok = :gen_tcp.send(client, "head\n")
      IO.inspect(:file.sendfile(@digits, client))
      :ok = :gen_tcp.send(client, "tail\n")
      :ok = :gen_tcp.close(client)
      IO.inspect({width, read_all(accepted, "")})
    end
  end

  # Files do not count, not even as something to send.
  defp statistics do
    IO.puts("statistics")
    {client, accepted} = pair()
    :ok = :gen_tcp.send(client, "head")
    {:ok, 10} = :file.sendfile(@digits, client)
    {:error, :enoent} = :file.sendfile(@missing, client)
    IO.inspect(:inet.getstat(client))
    {:ok, "head0123456789"} = :gen_tcp.recv(accepted, 14, @timeout)
    IO.inspect(:inet.getstat(accepted))
  end

  defp large_files do
    IO.puts("large files")
    size = byte_size(large())
    {:ok, file} = :file.open(@large, [:read, :raw, :binary])

    for active <- [false, true], {offset, bytes} <- [{0, 0}, {1_000_001, 0}, {17, 2_000_000}] do
      {client, accepted} = pair()
      main = self()

      {reader, down} =
        spawn_monitor(fn ->
          receive(do: (:go -> :ok))
          if active, do: :ok = :inet.setopts(accepted, active: true), else: nil
          data = if active, do: gather(accepted, ""), else: read_all(accepted, "")
          send(main, {:read, data})
        end)

      :ok = :gen_tcp.controlling_process(accepted, reader)
      send(reader, :go)
      sent = if bytes == 0, do: size - offset, else: bytes
      IO.inspect(:file.sendfile(file, client, offset, bytes, chunk_size: 4_096) == {:ok, sent})
      :ok = :gen_tcp.close(client)
      await(down)

      receive do
        {:read, data} -> IO.inspect(data == binary_part(large(), offset, sent))
      end
    end

    IO.inspect(:file.position(file, :cur))
  end

  # A file waits for as long as the peer does, whatever :send_timeout says.
  defp waiting do
    IO.puts("waiting")
    size = 20_000_000
    :ok = File.write("file-sendfile-other", :binary.copy("x", size))
    {client, accepted} = pair()
    :ok = :inet.setopts(client, send_timeout: 10, send_timeout_close: true)
    main = self()

    {_reader, down} =
      spawn_monitor(fn ->
        receive(after: (100 -> :ok))
        {:ok, data} = :gen_tcp.recv(accepted, size, @timeout)
        send(main, {:read, data == :binary.copy("x", size)})
      end)

    IO.inspect(:file.sendfile("file-sendfile-other", client))
    await(down)
    receive(do: ({:read, same} -> IO.inspect(same)))
    IO.inspect(:inet.getstat(client, [:send_oct, :send_cnt, :send_pend]))
  end

  # What others send goes out before or after a file, not within it.
  defp turns do
    IO.puts("turns")
    size = 20_000_000
    {client, accepted} = pair()
    main = self()

    {_sender, down} =
      spawn_monitor(fn ->
        receive(after: (50 -> :ok))
        send(main, :sending)
        :ok = :gen_tcp.send(client, "from another")
      end)

    {_reader, read} =
      spawn_monitor(fn ->
        receive(after: (150 -> :ok))
        {:ok, data} = :gen_tcp.recv(accepted, size + 12, @timeout)

        send(
          main,
          {:read, binary_part(data, size, 12),
           :binary.copy("x", size) == binary_part(data, 0, size)}
        )
      end)

    IO.inspect(:file.sendfile("file-sendfile-other", client))
    receive(do: (:sending -> :ok))
    await(down)
    await(read)
    receive(do: ({:read, last, same} -> IO.inspect({last, same})))
    :ok = File.rm("file-sendfile-other")
  end

  # Nothing to send is no error, even if the connection could not.
  defp shut_down do
    IO.puts("shut down")

    for keeps <- [false, true], active <- [false, true] do
      {client, _accepted} = pair()
      if keeps, do: :ok = :inet.setopts(client, exit_on_close: false), else: nil
      :ok = :gen_tcp.shutdown(client, :write)
      if active, do: :ok = :inet.setopts(client, active: true), else: nil
      IO.inspect(:file.sendfile(@empty, client))
      IO.inspect(:file.sendfile(@digits, client))
      IO.inspect(messages(client))
      ended(client)
    end

    # The program asked to hear of a reset, but not from the file.
    for active <- [false, true] do
      {client, _accepted} = pair()
      :ok = :inet.setopts(client, show_econnreset: true)
      :ok = :gen_tcp.shutdown(client, :write)
      if active, do: :ok = :inet.setopts(client, active: true), else: nil
      IO.inspect(:file.sendfile(@digits, client))
      IO.inspect(messages(client))
      ended(client)
    end

    # A file does not take the error that the next send still has to report.
    {client, _accepted} = pair()
    :ok = :gen_tcp.shutdown(client, :write)
    for path <- [@digits, @digits, @empty, @missing], do: IO.inspect(:file.sendfile(path, client))
    ended(client)
  end

  defp reset do
    IO.puts("reset")

    for shows <- [false, true], sends_file <- [true, false] do
      {client, accepted} = pair()
      if shows, do: :ok = :inet.setopts(client, show_econnreset: true), else: nil
      :ok = :inet.setopts(accepted, linger: {true, 0})
      :ok = :gen_tcp.close(accepted)
      until(fn -> gone(client) end)
      if sends_file, do: IO.inspect(:file.sendfile(@digits, client)), else: nil
      ended(client)
    end
  end

  # The peer of a connection that it has reset is gone.
  defp gone(socket), do: match?({:error, _}, :inet.peername(socket))

  # A read has found the end.
  defp finished do
    IO.puts("finished")

    for keeps <- [false, true] do
      {client, accepted} = pair()
      if keeps, do: :ok = :inet.setopts(client, exit_on_close: false), else: nil
      :ok = :gen_tcp.shutdown(accepted, :write)
      IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      IO.inspect(:file.sendfile(@digits, client))
      IO.inspect(:file.sendfile(@digits, client))
      if keeps, do: IO.inspect(:gen_tcp.recv(accepted, 20, @timeout)), else: ended(client)
    end
  end

  # A socket that is active sends files like any other.
  defp active do
    IO.puts("active")
    {client, accepted} = pair()
    :ok = :inet.setopts(client, active: true)
    :ok = :inet.setopts(accepted, active: :once)
    IO.inspect(:file.sendfile(@digits, client))
    IO.inspect(next(accepted))
    :ok = :gen_tcp.send(accepted, "reply")
    IO.inspect(next(client))
    :ok = :gen_tcp.close(accepted)
    IO.inspect(next(client))
    IO.inspect(:file.sendfile(@digits, client))
  end

  # The peer goes away while it still has most of a file to read.
  defp closed_while_sending do
    IO.puts("closed while sending")
    :ok = File.write("file-sendfile-other", :binary.copy("x", 20_000_000))

    for active <- [false, true] do
      {client, accepted} = pair()
      if active, do: :ok = :inet.setopts(client, active: true), else: nil

      {closer, down} =
        spawn_monitor(fn ->
          receive(do: (:go -> :ok))
          {:ok, "x"} = :gen_tcp.recv(accepted, 1, @timeout)
          receive(after: (50 -> :ok))
          :ok = :gen_tcp.close(accepted)
        end)

      :ok = :gen_tcp.controlling_process(accepted, closer)
      send(closer, :go)
      IO.inspect(:file.sendfile("file-sendfile-other", client))
      await(down)
      IO.inspect(messages(client))
      ended(client)
    end

    :ok = File.rm("file-sendfile-other")
  end

  # Others may use the socket while its owner waits for the peer to read.
  defp changed_while_sending do
    IO.puts("changed while sending")
    size = 20_000_000
    :ok = File.write("file-sendfile-other", :binary.copy("x", size))
    {client, accepted} = pair()

    {_other, down} =
      spawn_monitor(fn ->
        receive(after: (50 -> :ok))
        :ok = :inet.setopts(client, active: true)
        :ok = :gen_tcp.send(accepted, "hello")
        {:ok, data} = :gen_tcp.recv(accepted, size, @timeout)
        IO.inspect(byte_size(data))
      end)

    result = :file.sendfile("file-sendfile-other", client)
    await(down)
    IO.inspect({result, next(client)})

    # A read of another process finds the end, and so does the file.
    {client, accepted} = pair()

    {_other, down} =
      spawn_monitor(fn ->
        receive(after: (50 -> :ok))
        :ok = :gen_tcp.shutdown(accepted, :write)
        IO.inspect(:gen_tcp.recv(client, 0, @timeout))
      end)

    result = :file.sendfile("file-sendfile-other", client)
    await(down)
    IO.inspect(result)
    ended(client)
  end

  # The socket closes with its owner, in the middle of a file.
  defp killed do
    IO.puts("killed")
    {client, accepted} = pair()

    {sender, down} =
      spawn_monitor(fn ->
        receive(do: (:go -> :ok))
        IO.inspect(:file.sendfile("file-sendfile-other", client))
      end)

    :ok = :gen_tcp.controlling_process(client, sender)
    send(sender, :go)
    IO.inspect(:gen_tcp.recv(accepted, 1, @timeout))
    Process.exit(sender, :kill)
    receive(do: ({:DOWN, ^down, :process, _process, reason} -> IO.inspect(reason == :killed)))
    IO.inspect(byte_size(read_all(accepted, "")) < 19_999_999)
    IO.inspect(:gen_tcp.send(client, "late"))
    :ok = File.rm("file-sendfile-other")
  end

  # Headers and a file, or a part of it, as web servers send them.
  defp server do
    IO.puts("server")
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, nodelay: true])

    {server, down} =
      spawn_monitor(fn ->
        receive(do: (:go -> :ok))

        for _request <- 1..3 do
          {:ok, socket} = :gen_tcp.accept(listener, @timeout)
          respond(socket, :gen_tcp.recv(socket, 0, @timeout))
          :ok = :gen_tcp.close(socket)
        end
      end)

    :ok = :gen_tcp.controlling_process(listener, server)
    {:ok, port} = :inet.port(listener)
    send(server, :go)

    for request <- ["GET digits 0 0\n", "GET digits 2 5\n", "GET missing 0 0\n"] do
      {:ok, socket} = :gen_tcp.connect(@ip, port, [:binary, active: false])
      :ok = :gen_tcp.send(socket, request)
      IO.inspect(read_all(socket, ""))
    end

    await(down)
  end

  defp respond(socket, {:ok, request}) do
    ["GET", name, offset, length] = String.split(String.trim(request), " ")

    case :file.open("file-sendfile-" <> name, [:read, :raw, :binary]) do
      {:ok, file} ->
        :ok = :gen_tcp.send(socket, "HTTP/1.1 200 OK\r\n\r\n")
        {offset, length} = {String.to_integer(offset), String.to_integer(length)}
        {:ok, _sent} = :file.sendfile(file, socket, offset, length, [])
        :ok = :file.close(file)

      _ ->
        :ok = :gen_tcp.send(socket, "HTTP/1.1 404 Not Found\r\n\r\n")
    end
  end

  defp respond(_socket, _error), do: :error

  # What is left to do on a connection that has ended.
  defp ended(socket) do
    for _time <- 1..2, do: IO.inspect(:gen_tcp.send(socket, "late"))
    for _time <- 1..2, do: IO.inspect(:gen_tcp.recv(socket, 0, @timeout))
    IO.inspect(:file.sendfile(@digits, socket))
    IO.inspect(:inet.getstat(socket, [:send_oct, :send_cnt]))
  end

  defp received(_socket, 0), do: ""

  defp received(socket, count) do
    {:ok, data} = :gen_tcp.recv(socket, count, @timeout)
    data
  end

  defp received_now(socket) do
    case :gen_tcp.recv(socket, 10, 0) do
      {:ok, data} -> data
      {:error, reason} -> Atom.to_string(reason)
      _ -> "none"
    end
  end

  defp read_all(socket, data) do
    case :gen_tcp.recv(socket, 0, @timeout) do
      {:ok, more} -> read_all(socket, data <> more)
      _ -> data
    end
  end

  defp gather(socket, data) do
    receive do
      {:tcp, ^socket, more} -> gather(socket, data <> more)
      {:tcp_closed, ^socket} -> data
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

  defp next(socket) do
    receive do
      {:tcp, ^socket, data} -> {:tcp, data}
      {:tcp_error, ^socket, reason} -> {:tcp_error, reason}
      {:tcp_closed, ^socket} -> {:tcp_closed, :none}
    after
      @timeout -> {:nothing, :none}
    end
  end

  defp in_another(call) do
    {_process, down} = spawn_monitor(call)
    await(down)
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

  defp set_packet(socket, 1), do: :inet.setopts(socket, packet: 1)
  defp set_packet(socket, 2), do: :inet.setopts(socket, packet: 2)
  defp set_packet(socket, 4), do: :inet.setopts(socket, packet: 4)
  defp set_packet(socket, :line), do: :inet.setopts(socket, packet: :line)

  defp pair, do: pair(@ip)

  defp pair({_, _, _, _} = ip) do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(ip, port, [:binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {client, accepted}
  end

  defp pair({_, _, _, _, _, _, _, _} = ip) do
    {:ok, listener} = :gen_tcp.listen(0, [:inet6, :binary, active: false, ip: ip])
    {:ok, port} = :inet.port(listener)
    {:ok, client} = :gen_tcp.connect(ip, port, [:inet6, :binary, active: false])
    {:ok, accepted} = :gen_tcp.accept(listener, @timeout)
    {client, accepted}
  end
end
