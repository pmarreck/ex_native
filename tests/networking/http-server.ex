# An HTTP/1.1 server and its clients, which read what they get from each other
# with :erlang.decode_packet/3. As in Bandit, one process accepts connections and
# a GenServer serves each of them from the messages of an active: :once socket.
defmodule NativeHttpServer do
  @ip {127, 0, 0, 1}
  # Only a hang takes this long.
  @timeout 10_000
  @line_limit 100

  def main do
    {:ok, listener} = :gen_tcp.listen(0, [:binary, active: false, ip: @ip, backlog: 64])
    {:ok, port} = :inet.port(listener)
    {acceptor, monitor} = spawn_monitor(fn -> accept(listener) end)
    one_request(port)
    kept_alive(port)
    pipelined(port)
    in_parts(port)
    refused(port)
    unfinished(port)
    with_charlists(port)
    absolute(port)
    at_once(port)
    failure()
    IO.inspect(:gen_tcp.close(listener))

    receive do
      {:DOWN, ^monitor, :process, ^acceptor, :normal} -> IO.puts("done")
    after
      @timeout -> IO.puts("the acceptor goes on")
    end
  end

  # Closing the listener ends the process.
  defp accept(listener) do
    case :gen_tcp.accept(listener) do
      {:ok, socket} ->
        {:ok, connection} = GenServer.start(NativeHttpServer.Connection, socket)
        :ok = :gen_tcp.controlling_process(socket, connection)
        GenServer.cast(connection, :ready)
        accept(listener)

      _ ->
        :ok
    end
  end

  defp connect(port) do
    {:ok, socket} = :gen_tcp.connect(@ip, port, [:binary, active: false, nodelay: true])
    socket
  end

  # Reads a response, and returns it with what comes after it.
  defp response(socket, buffer) do
    case :erlang.decode_packet(:http_bin, buffer, []) do
      {:ok, {:http_response, version, status, reason}, rest} ->
        fields(socket, rest, {version, status, reason}, [], 0)

      {:more, _} ->
        case :gen_tcp.recv(socket, 0, @timeout) do
          {:ok, data} -> response(socket, buffer <> data)
          _ -> {:closed, buffer}
        end

      _ ->
        {:no_response, buffer}
    end
  end

  defp fields(socket, buffer, status, headers, size) do
    case :erlang.decode_packet(:httph_bin, buffer, []) do
      {:ok, {:http_header, _, :"Content-Length", _, value}, rest} ->
        fields(socket, rest, status, headers, String.to_integer(value))

      {:ok, {:http_header, index, name, original, value}, rest} ->
        fields(socket, rest, status, [{index, name, original, value} | headers], size)

      {:ok, :http_eoh, rest} ->
        {body, rest} = body(socket, rest, size)
        {{status, Enum.reverse(headers), body}, rest}

      {:more, _} ->
        {:ok, data} = :gen_tcp.recv(socket, 0, @timeout)
        fields(socket, buffer <> data, status, headers, size)

      _ ->
        {:no_header, buffer}
    end
  end

  defp body(_socket, buffer, size) when byte_size(buffer) >= size do
    {binary_part(buffer, 0, size), binary_part(buffer, size, byte_size(buffer) - size)}
  end

  defp body(socket, buffer, size) do
    {:ok, data} = :gen_tcp.recv(socket, size - byte_size(buffer), @timeout)
    body(socket, buffer <> data, size)
  end

  defp one_request(port) do
    IO.puts("one request")

    for request <- [
          "GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n",
          "GET / HTTP/1.0\r\n\r\n",
          "\r\nGET /missing HTTP/1.0\r\n\r\n",
          "get / HTTP/1.0\n\n"
        ] do
      socket = connect(port)
      :ok = :gen_tcp.send(socket, request)
      {response, rest} = response(socket, "")
      IO.inspect({response, rest, :gen_tcp.recv(socket, 0, @timeout)})
      :gen_tcp.close(socket)
    end
  end

  defp kept_alive(port) do
    IO.puts("kept alive")
    socket = connect(port)

    for request <- [
          "GET / HTTP/1.1\r\nHost: a\r\n\r\n",
          "POST /echo HTTP/1.1\r\nHost: a\r\nContent-Length: 11\r\n\r\nhello world",
          "PATCH /name HTTP/1.1\r\nHost: a\r\ncontent-length: 5\r\n\r\nvalue",
          "OPTIONS * HTTP/1.1\r\nHost: a\r\n\r\n",
          "GET /headers HTTP/1.1\r\nHOST: a\r\nx-Custom-header:  b \r\nAccept: a,\r\n b\r\n\r\n",
          "DELETE / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n"
        ] do
      :ok = :gen_tcp.send(socket, request)
      IO.inspect(response(socket, ""))
    end

    IO.inspect(:gen_tcp.recv(socket, 0, @timeout))
    :gen_tcp.close(socket)
  end

  # All requests are there before the first response.
  defp pipelined(port) do
    IO.puts("pipelined")
    socket = connect(port)

    :ok =
      :gen_tcp.send(socket, [
        "POST /echo HTTP/1.1\r\nContent-Length: 3\r\n\r\none",
        "PATCH /two HTTP/1.1\r\nContent-Length: 3\r\n\r\ntwo",
        "GET / HTTP/1.1\r\nConnection: close\r\n\r\n"
      ])

    {first, rest} = response(socket, "")
    {second, rest} = response(socket, rest)
    {third, rest} = response(socket, rest)
    IO.inspect([first, second, third, rest])
    IO.inspect(response(socket, ""))
    :gen_tcp.close(socket)
  end

  # What a request says does not depend on how it arrives.
  defp in_parts(port) do
    IO.puts("in parts")

    request =
      "POST /echo HTTP/1.1\r\nHost: a\r\nX-Long: a\r\n b\r\nContent-Length: 6\r\n\r\nin\r\n\r\n"

    for size <- [1, 7, 64] do
      socket = connect(port)
      send_parts(socket, request, size)
      IO.inspect({size, response(socket, "")})
      :gen_tcp.close(socket)
    end
  end

  defp send_parts(socket, data, size) when byte_size(data) <= size do
    :ok = :gen_tcp.send(socket, data)
  end

  defp send_parts(socket, data, size) do
    <<part::binary-size(^size), rest::binary>> = data
    :ok = :gen_tcp.send(socket, part)
    send_parts(socket, rest, size)
  end

  defp refused(port) do
    IO.puts("refused")
    long = String.duplicate("a", @line_limit)

    for request <- [
          "nonsense\r\n\r\n",
          "GET / HTTP/2.0\r\n\r\n",
          "GET /" <> long <> " HTTP/1.1\r\n\r\n",
          "GET / HTTP/1.1\r\nHost : a\r\n\r\n",
          "GET / HTTP/1.1\r\nCookie: " <> long <> "\r\n\r\n",
          # Lines without an end are too long as well.
          "GET /" <> long,
          "GET host:80 HTTP/1.0\r\n\r\n",
          "HTTP/1.1 200 OK\r\n\r\n"
        ] do
      socket = connect(port)
      :ok = :gen_tcp.send(socket, request)
      {response, ""} = response(socket, "")
      IO.inspect({response, :gen_tcp.recv(socket, 0, @timeout)})
      :gen_tcp.close(socket)
    end
  end

  # The server gives up a connection that ends within a request.
  defp unfinished(port) do
    IO.puts("unfinished")
    socket = connect(port)
    :ok = :gen_tcp.send(socket, "GET / HTTP/1.1\r\nHost:")
    :ok = :gen_tcp.shutdown(socket, :write)
    IO.inspect(response(socket, ""))
    :gen_tcp.close(socket)
  end

  defp with_charlists(port) do
    IO.puts("charlists")
    socket = connect(port)
    :ok = :gen_tcp.send(socket, "PATCH /a HTTP/1.0\r\nContent-Length: 1\r\n\r\nb")
    {:ok, data} = :gen_tcp.recv(socket, 0, @timeout)
    data = data <> remaining(socket)
    {:ok, {:http_response, {1, 1}, 200, reason}, rest} = :erlang.decode_packet(:http, data, [])
    IO.puts(reason)
    IO.inspect(charlist_fields(rest))
    :gen_tcp.close(socket)
  end

  defp charlist_fields(data) do
    case :erlang.decode_packet(:httph, data, []) do
      {:ok, {:http_header, _, name, original, value}, rest} ->
        [{name, original, value} | charlist_fields(rest)]

      _ ->
        []
    end
  end

  defp remaining(socket) do
    case :gen_tcp.recv(socket, 0, @timeout) do
      {:ok, data} -> data <> remaining(socket)
      _ -> ""
    end
  end

  defp absolute(port) do
    IO.puts("absolute")
    socket = connect(port)
    target = "http://127.0.0.1:" <> Integer.to_string(port) <> "/a?b"
    :ok = :gen_tcp.send(socket, "PATCH " <> target <> " HTTP/1.0\r\ncontent-length: 1\r\n\r\nc")
    IO.inspect(response(socket, ""))
    :gen_tcp.close(socket)
  end

  # Each of several clients gets the answers to its own requests.
  defp at_once(port) do
    IO.puts("at once")
    parent = self()

    clients =
      for number <- 1..16 do
        spawn_link(fn ->
          socket = connect(port)
          bodies = for turn <- 1..5, do: echo(socket, "#{number}/#{turn}", rem(number, 5) + 1)
          :gen_tcp.close(socket)
          send(parent, {self(), bodies})
        end)
      end

    for client <- clients do
      receive do
        {^client, bodies} -> IO.inspect(bodies)
      after
        @timeout -> IO.puts("a client got no answer")
      end
    end
  end

  # What a process that fails in the call reports.
  defp failure do
    IO.puts("failure")

    for size <- [-1, 4_294_967_296] do
      try do
        :erlang.decode_packet(:http_bin, "GET / HTTP/1.1\r\n", packet_size: size)
      rescue
        ArgumentError ->
          case __STACKTRACE__ do
            [{:erlang, :decode_packet, [_, line, options], _} | _] when is_binary(line) ->
              IO.puts(line)
              IO.inspect(is_list(options))

            _ ->
              IO.puts("another failure")
          end
      end
    end
  end

  defp echo(socket, text, size) do
    length = text |> byte_size() |> Integer.to_string()
    request = "POST /echo HTTP/1.1\r\ncontent-length: " <> length <> "\r\n\r\n" <> text
    send_parts(socket, request, size)

    case response(socket, "") do
      {{{{1, 1}, 200, "OK"}, _, body}, ""} -> body
      _ -> "another answer"
    end
  end
end

defmodule NativeHttpServer.Connection do
  use GenServer

  @line_limit 100

  def init(socket), do: {:ok, {socket, ""}}

  # The process owns the socket now.
  def handle_cast(:ready, state), do: serve(state)

  def handle_info({:tcp, socket, data}, {socket, buffer}) do
    serve({socket, buffer <> data})
  end

  def handle_info({:tcp_closed, _}, state), do: {:stop, :normal, state}
  def handle_info({:tcp_error, _, _}, state), do: {:stop, :normal, state}

  # Answers the requests in the buffer, and waits for the rest of the next.
  defp serve({socket, buffer} = state) do
    case request(buffer) do
      {:refused, status} ->
        respond(socket, status, [{"connection", "close"}], "")
        close(state)

      {:ok, request, rest} ->
        {status, body} = answer(request)

        if keeps_alive?(request) do
          respond(socket, status, [], body)
          serve({socket, rest})
        else
          respond(socket, status, [{"connection", "close"}], body)
          close(state)
        end

      _ ->
        :inet.setopts(socket, active: :once)
        {:noreply, state}
    end
  end

  defp close({socket, _} = state) do
    :gen_tcp.close(socket)
    {:stop, :normal, state}
  end

  defp request(buffer) do
    case :erlang.decode_packet(:http_bin, buffer, packet_size: @line_limit) do
      {:more, _} ->
        :more

      {:ok, {:http_request, method, target, version}, rest} when version in [{1, 1}, {1, 0}] ->
        case headers(rest, []) do
          {:ok, headers, rest} ->
            request = %{
              method: to_string(method),
              target: target,
              version: version,
              headers: headers
            }

            with_body(request, rest)

          {:refused, status} ->
            {:refused, status}

          _ ->
            :more
        end

      {:ok, {:http_request, _, _, _}, _} ->
        {:refused, 505}

      # A client may send an empty line before its request.
      {:ok, {:http_error, "\r\n"}, rest} ->
        request(rest)

      {:ok, _, _} ->
        {:refused, 400}

      _ ->
        {:refused, 414}
    end
  end

  defp headers(buffer, found) do
    case :erlang.decode_packet(:httph_bin, buffer, packet_size: @line_limit) do
      {:more, _} ->
        :more

      {:ok, {:http_header, _, name, _, value}, rest} ->
        headers(rest, [{name |> to_string() |> String.downcase(:ascii), value} | found])

      {:ok, :http_eoh, rest} ->
        {:ok, Enum.reverse(found), rest}

      {:ok, {:http_error, _}, _} ->
        {:refused, 400}

      _ ->
        {:refused, 431}
    end
  end

  defp with_body(request, rest) do
    size = request.headers |> header("content-length", "0") |> String.to_integer()

    if byte_size(rest) < size do
      :more
    else
      <<body::binary-size(^size), rest::binary>> = rest
      {:ok, Map.put(request, :body, body), rest}
    end
  end

  defp header(headers, name, default) do
    case List.keyfind(headers, name, 0) do
      {_, value} -> value
      _ -> default
    end
  end

  defp keeps_alive?(%{version: {1, 0}}), do: false
  defp keeps_alive?(request), do: header(request.headers, "connection", "") != "close"

  defp answer(%{target: {:abs_path, path}} = request), do: answer(request, path)
  defp answer(%{target: {:absoluteURI, :http, _, _, path}} = request), do: answer(request, path)
  defp answer(%{method: "OPTIONS", target: :*}), do: {200, "GET, POST, PATCH"}
  defp answer(_), do: {400, "target"}

  defp answer(%{method: "GET"}, "/"), do: {200, "hello"}
  defp answer(%{method: "GET"} = request, "/headers"), do: {200, inspect(request.headers)}
  defp answer(%{method: "POST", body: body}, "/echo"), do: {200, body}

  defp answer(%{method: "PATCH", body: body}, "/" <> name),
    do: {200, name <> "=" <> String.upcase(body)}

  defp answer(_, _), do: {404, "not found"}

  defp respond(socket, status, headers, body) do
    lines = for {name, value} <- headers, do: [name, ": ", value, "\r\n"]

    :gen_tcp.send(socket, [
      ["HTTP/1.1 ", Integer.to_string(status), " ", reason(status), "\r\n"],
      ["content-length: ", Integer.to_string(byte_size(body)), "\r\n"],
      ["x-server: native\r\n" | lines],
      "\r\n",
      body
    ])
  end

  defp reason(200), do: "OK"
  defp reason(400), do: "Bad Request"
  defp reason(404), do: "Not Found"
  defp reason(414), do: "URI Too Long"
  defp reason(431), do: "Request Header Fields Too Large"
  defp reason(505), do: "HTTP Version Not Supported"
end
