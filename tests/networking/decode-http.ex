# The lines of HTTP that :erlang.decode_packet/3 finds, as Bandit reads them. It
# does no I/O, so both targets have it.
defmodule NativeDecodeHttp do
  @known ~w(Cache-Control Connection Date Pragma Transfer-Encoding Upgrade Via Accept) ++
           ~w(Accept-Charset Accept-Encoding Accept-Language Authorization From Host) ++
           ~w(If-Modified-Since If-Match If-None-Match If-Range If-Unmodified-Since) ++
           ~w(Max-Forwards Proxy-Authorization Range Referer User-Agent Age Location) ++
           ~w(Proxy-Authenticate Public Retry-After Server Vary Warning Www-Authenticate) ++
           ~w(Allow Content-Base Content-Encoding Content-Language Content-Length) ++
           ~w(Content-Location Content-Md5 Content-Range Content-Type Etag Expires) ++
           ~w(Last-Modified Accept-Ranges Set-Cookie Set-Cookie2 X-Forwarded-For Cookie) ++
           ~w(Keep-Alive Proxy-Connection)

  def main do
    methods()
    targets()
    absolute_targets()
    versions()
    responses()
    known_headers()
    other_headers()
    header_values()
    header_limits()
    byte_by_byte()
    messages()
    typed()
  end

  # This call does not reach the code for start lines.
  def header_only, do: IO.inspect(:erlang.decode_packet(:httph_bin, "Host: a\r\n\r\n", []))

  # Both forms of a start line, with binaries and with charlists.
  defp start(line, options \\ []) do
    IO.inspect(:erlang.decode_packet(:http_bin, line, options))
    IO.inspect(:erlang.decode_packet(:http, line, options))
  end

  defp header(line, options \\ []) do
    IO.inspect(:erlang.decode_packet(:httph_bin, line, options))
    IO.inspect(:erlang.decode_packet(:httph, line, options))
  end

  defp methods do
    IO.puts("methods")
    methods = ~w(OPTIONS GET HEAD POST PUT DELETE TRACE CONNECT PATCH PROPFIND get Get GETS GE X)
    for method <- methods, do: start(method <> " / HTTP/1.1\r\n")
    # What may be part of a method, and what may not.
    for byte <- 0..255, do: IO.inspect({byte, method_with(byte)})
    for method <- ["", " GET", "GET\t", "GET ", "GET", "\t"], do: start(method <> " /\r\n")
    start("GET\r\n")
    start("GET \r\n")
  end

  defp method_with(byte) do
    case :erlang.decode_packet(:http_bin, <<"A", byte, "B / HTTP/1.1\n">>, []) do
      {:ok, {:http_request, method, target, _}, ""} -> {to_string(method), target}
      {:ok, {:http_error, line}, rest} -> {line, rest}
      _ -> :other
    end
  end

  defp targets do
    IO.puts("targets")

    targets =
      ~w(* / /a /a/b?c=d&e#f // /* ** *a a ab a/b a?b ? : :: a: :a a:b a:b:c host:443 [::1]:443) ++
        ~w(mailto:me@example.com urn:a:b ftp://host/path http http: http:/ http:/a http:a https:/a) ++
        ~w(httpx://a xhttp://a /http://a /a:b é /é) ++ [<<255>>, <<255, 0>>, "/a\vb", "/a\0b"]

    for target <- targets, do: start("GET " <> target <> " HTTP/1.1\r\n")
  end

  defp absolute_targets do
    IO.puts("absolute targets")

    hosts =
      ["", "host", "example.com", "user@host", "[::1]", "[FEDC::3210]", "[]", "[::1", "::1]"] ++
        ["[a]b", "x[::1]", "host]", "é"]

    for host <- hosts, end_of_host <- ["", "/", ":80", ":8080/a?b=c:d/e", ":", ":/", ":0/"] do
      start("GET http://" <> host <> end_of_host <> " HTTP/1.1\r\n")
    end

    # OTP reads a port into 32 bits, and has none if there is more than digits.
    ports =
      ~w(00080 65536 2147483647 2147483648 4294967295 4294967296 4294967376) ++
        ~w(99999999999999999999 80a a80 -1 +80 80:90 80: :80)

    for port <- ports, host <- ["host", "[::1]"] do
      start("GET https://" <> host <> ":" <> port <> "/ HTTP/1.1\r\n")
    end

    for prefix <- ~w(HTTP:// HtTp:// HTTPS:// hTTps:// http:// https://) do
      start("GET " <> prefix <> "Host/Path HTTP/1.1\r\n")
      start("GET " <> prefix <> " HTTP/1.1\r\n")
      start("GET " <> prefix <> "?q=/a HTTP/1.1\r\n")
    end
  end

  defp versions do
    IO.puts("versions")

    versions =
      ["", " ", "HTTP/1.0", "HTTP/1.1", "HTTP/2.0", "HTTP/0.9", "HTTP/10.25", "HTTP/01.01"] ++
        ["HTTP/4294967297.1", "HTTP/1.2147483648", "HTTP/1.1 ", "HTTP/1.1x", "HTTP/1.1 more"] ++
        ["HTTP/1.1.1", "HTTP/1", "HTTP/1.", "HTTP/.1", "HTTP/1.x", "HTTP/1,1", "HTTP/ 1.1"] ++
        ["HTTP/", "HTTP", "http/1.1", "HTTPS/1.1", "x", "x HTTP/1.1", "HTTP/-1.1"]

    for version <- versions, do: start("GET / " <> version <> "\r\n")
    IO.puts("spaces")
    start("GET  /\t\tHTTP/1.1\r\n")
    start("GET\t/ \t HTTP/1.1 \t\r\n")
    start("GET\v/ HTTP/1.1\r\n")
    start("GET /\r HTTP/1.1\r\n")
    IO.puts("ends of lines")

    for end_of_line <- ["\r\n", "\n", "\r", "", "\r\r\n", "\n\r", "\r\nrest", "\nrest", "\n\n"] do
      start("GET / HTTP/1.1" <> end_of_line)
      start("GET /" <> end_of_line)
      start("HTTP/1.1 200 OK" <> end_of_line)
      start(end_of_line)
    end

    # No line of a request goes on in the next.
    start("GET /\r\n HTTP/1.1\r\n")
    # A binary that starts within a byte of another.
    <<_::3, data::binary-size(18), _::5>> = <<1::3, "GET / HTTP/1.1\r\nab", 0::5>>
    start(data)
  end

  defp responses do
    IO.puts("responses")

    lines =
      ["1.1 200 OK", "1.0 404 Not Found", "1.1 200", "1.1 200 ", "1.1 200  OK ", "1.1\t200\tOK"] ++
        ["1.1 ", "1.1", "1.1  ", "1.1 OK", "1.1 200OK", "1.1 -200 OK", "1.1 0 OK", "1.1 1 1 1"] ++
        ["1.1 99999999999 Large", "1.1 4294967496 OK", "1.1 2147483648 OK", "4294967297.0 200 OK"] ++
        ["1 200 OK", "1. 200 OK", ".1 200 OK", "x.1 200 OK", "1.x 200 OK", "1.1x 200 OK", "", " "] ++
        ["2.0 200 OK", "1.1 200 é", "1.1 200 a\rb", "1.1 200 \0"]

    for line <- lines, do: start("HTTP/" <> line <> "\r\nrest")
    start("HTTP\r\n")
    start("http/1.1 200 OK\r\n")
    start(" HTTP/1.1 200 OK\r\n")
  end

  # Each name that OTP has an atom for, however it is written.
  defp known_headers do
    IO.puts("known headers")

    for name <- @known do
      header(name <> ": value\r\n\r\n")
      IO.inspect(names(name))
    end
  end

  defp names(name) do
    for name <- [String.downcase(name), String.upcase(name), swap_case(name), name <> "s"] do
      case :erlang.decode_packet(:httph_bin, name <> ":\n\n", []) do
        {:ok, {:http_header, index, known, original, ""}, "\n"} -> {index, known, original}
        _ -> :other
      end
    end
  end

  defp swap_case(name) do
    for <<byte <- name>>, into: "" do
      if byte in ?a..?z, do: <<byte - 32>>, else: String.downcase(<<byte>>)
    end
  end

  defp other_headers do
    IO.puts("other headers")

    names =
      ~w(x X x-custom X-CUSTOM-HEADER sec-websocket-key DNT origin TE - -- -a --a a- a--b A-) ++
        ~w(a1b2-C3d4 1a-2B snake_CASE a.B a'B ~x access-control-allow-origin HOST-NAME) ++
        ["", " a", "a ", "a b", "a\tb", "é", "a(b", "a/b", "a\0b", "\d", "(a)"]

    for name <- names do
      header(name <> ": Value\r\n\r\n")
      header(name <> "\r\n\r\n")
    end

    # OTP leaves a name of more than 50 bytes as it is.
    for size <- [49, 50, 51, 120] do
      name = binary_part(String.duplicate("ab-CD", 30), 0, size)
      header(name <> ": value\r\n\r\n")
    end

    for byte <- 0..255 do
      IO.inspect({byte, :erlang.decode_packet(:httph_bin, <<byte, "A", byte, ":\n\n">>, [])})
    end
  end

  defp header_values do
    IO.puts("header values")

    values =
      ["", " ", " \t ", "a", "  a", "a  ", "\ta\t", "a b", ":", ": a", "a: b", "é", "a\rb", "\0"] ++
        ["\va", "a\r", "\r"]

    for value <- values, end_of_line <- ["\r\n\r\n", "\n\n"] do
      header("Host:" <> value <> end_of_line)
      header("X-Host:" <> value <> end_of_line)
    end

    # A value goes on in lines that start with a space, which OTP keeps.
    IO.puts("folded values")

    lines =
      [
        "a\r\n b\r\n",
        "a\n\tb\n",
        "a\r\n b\r\n c\r\n",
        "\r\n a\r\n",
        "a\r\n \r\n",
        "a\r\n b",
        "a\r\n "
      ] ++
        ["a\r\n", "a\n"]

    for line <- lines, rest <- ["", "\r\n", "X: y\r\n", " c\r\n\r\n"] do
      header("Host: " <> line <> rest)
    end

    # Only a line of more than two bytes does.
    IO.puts("ends of headers")

    for line <-
          ["\r\n", "\n", "\r\nrest", "\nrest", "\r\n x", "\n x", "\r\n\r\n", "\n\n", "\r"] ++
            ["", "a\n b\n", "\r\r\n\n", " \r\n\r\n", "\t\n\n", "ab\n c\n\n", ":\n a\n\n"] do
      header(line)
    end
  end

  # HTTP takes the length of a line for a limit too, if it has no other.
  defp header_limits do
    IO.puts("limits of HTTP lines")

    for size <- [0, 1, 13, 14, 15, 16, 17, 100],
        options <- [
          [packet_size: size],
          [line_length: size],
          [packet_size: 15, line_length: size]
        ] do
      IO.inspect(options)

      for data <-
            ["GET / HTTP/1\r\nrest", "GET / HTTP/1.1", "Host: a.b.c\r\n\r\n", "Host: a.b.c\r\n"] ++
              ["Host: a\r\n b\r\n\r\n", "Host: a\r\n b.c.d.e.f\r\n\r\n", "\r\n", "\n"] do
        IO.inspect({data, :erlang.decode_packet(:http_bin, data, options)})
        IO.inspect({data, :erlang.decode_packet(:httph_bin, data, options)})
      end
    end
  end

  defp byte_by_byte do
    IO.puts("byte by byte")
    request = "PATCH /a HTTP/1.1\r\nHost: a\r\nX-Long: a\r\n b\r\n\r\nbody"

    for size <- 0..byte_size(request) do
      data = binary_part(request, 0, size)
      IO.inspect({size, :erlang.decode_packet(:http_bin, data, [])})
      IO.inspect({size, :erlang.decode_packet(:http, data, [])})
    end

    <<"PATCH /a HTTP/1.1\r\n", headers::binary>> = request

    for size <- 0..byte_size(headers) do
      IO.inspect({size, :erlang.decode_packet(:httph_bin, binary_part(headers, 0, size), [])})
    end

    # What is found does not depend on how the bytes arrive.
    bytes = for <<byte <- request>>, do: <<byte>>
    IO.inspect(feed(%{buffer: "", method: nil, headers: []}, bytes))
    IO.inspect(feed(%{buffer: "", method: nil, headers: []}, [request]))
  end

  defp feed(%{method: nil} = state, chunks) do
    case :erlang.decode_packet(:http_bin, state.buffer, packet_size: 100) do
      {:more, _} ->
        more(state, chunks)

      {:ok, {:http_request, method, _, _}, rest} ->
        feed(%{state | method: to_string(method), buffer: rest}, chunks)

      _ ->
        :unexpected
    end
  end

  defp feed(state, chunks) do
    case :erlang.decode_packet(:httph_bin, state.buffer, packet_size: 100) do
      {:more, _} ->
        more(state, chunks)

      {:ok, {:http_header, _, name, _, value}, rest} ->
        header = {name |> to_string() |> String.downcase(:ascii), value}
        feed(%{state | headers: [header | state.headers], buffer: rest}, chunks)

      {:ok, :http_eoh, rest} ->
        {:done, state.method, Enum.reverse(state.headers), rest <> Enum.join(chunks)}

      _ ->
        :unexpected
    end
  end

  defp more(state, [chunk | chunks]), do: feed(%{state | buffer: state.buffer <> chunk}, chunks)
  defp more(_, []), do: {:unexpected, "end"}

  # Whole messages, as clients and servers send them.
  defp messages do
    IO.puts("messages")

    IO.inspect(
      message(
        "\r\nGET /posts?page=2 HTTP/1.1\r\nHost: example.com:4000\r\nUser-Agent: curl/8.9.1\r\n" <>
          "Accept: */*\r\naccept-encoding: gzip, br\r\nx-request-id: F00\r\nCookie: a=b; c=d\r\n\r\n"
      )
    )

    IO.inspect(
      message(
        "POST /login HTTP/1.1\r\nhost: example.com\r\ncontent-type: application/json\r\n" <>
          "content-length: 7\r\nconnection: close\r\n\r\n{\"a\":1}"
      )
    )

    IO.inspect(message("PATCH http://example.com/a HTTP/1.0\nContent-Length: 0\n\n"))
    IO.inspect(message("OPTIONS * HTTP/1.1\r\nHost: a\r\n\r\n"))
    IO.inspect(message("CONNECT example.com:443 HTTP/1.1\r\nHost: example.com\r\n\r\n"))
    IO.inspect(message("GET / HTTP/3.0\r\n\r\n"))
    IO.inspect(message("GET / HTTP/1.1\r\nbad header\r\n\r\n"))
    IO.inspect(message("GET / HTTP/1.1\r\nHost: a"))

    IO.inspect(
      message(
        "HTTP/1.1 301 Moved Permanently\r\nLocation: /b\r\nSet-Cookie: a=1\r\nset-cookie: b=2\r\n" <>
          "Server: test\r\nstrict-transport-security: max-age=1\r\n\r\n"
      )
    )
  end

  defp message(data) do
    case :erlang.decode_packet(:http_bin, data, packet_size: 10_000) do
      {:ok, {:http_request, method, target, version}, rest} when version in [{1, 1}, {1, 0}] ->
        {:request, to_string(method), target(target, to_string(method)), headers(rest, [])}

      {:ok, {:http_request, _, _, {major, minor}}, _} ->
        {:unsupported, "HTTP/#{major}.#{minor}"}

      {:ok, {:http_response, {1, _}, status, reason}, rest} ->
        {:response, status + 0, String.upcase(reason), headers(rest, [])}

      {:ok, {:http_error, "\r\n"}, rest} ->
        message(rest)

      {:ok, {:http_error, line}, _} ->
        {:bad_line, line}

      {:more, _} ->
        :incomplete

      _ ->
        :too_long
    end
  end

  defp target({:abs_path, path}, _), do: {nil, nil, nil, path}

  defp target({:absoluteURI, scheme, host, port, path}, _),
    do: {to_string(scheme), host, port, path}

  defp target(:*, "OPTIONS"), do: {nil, nil, nil, :*}
  defp target({:scheme, host, port}, "CONNECT"), do: {nil, host, String.to_integer(port), nil}
  defp target(other, _), do: {:unexpected, inspect(other), nil, nil}

  defp headers(data, found) do
    case :erlang.decode_packet(:httph_bin, data, packet_size: 10_000) do
      {:ok, {:http_header, _, name, _, value}, rest} ->
        headers(rest, [{name |> to_string() |> String.downcase(:ascii), value} | found])

      {:ok, :http_eoh, body} ->
        {Enum.reverse(found), body}

      {:ok, {:http_error, line}, _} ->
        {:bad_header, line}

      _ ->
        :incomplete
    end
  end

  # The packet type decides what a call can find. These accept nothing else.
  defp typed do
    IO.puts("types of lines")
    {:ok, {:http_response, {major, minor}, status, reason}, ""} = found("HTTP/1.1 404 No\n")
    IO.inspect(major * 100_000 + minor * 10_000 + status)
    IO.puts(reason <> "!")

    {:ok, {:http_header, index, name, original, value}, "\n"} =
      :erlang.decode_packet(:httph, "x-A: b\n\n", [])

    IO.puts("#{index + 1} #{name} " <> List.to_string(original ++ value))
  end

  defp found(line), do: :erlang.decode_packet(:http_bin, line, [])
end
