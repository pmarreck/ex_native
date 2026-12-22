defmodule ExNative.Std.Erlang.UriString do
  @moduledoc false

  def quote(data) when is_binary(data), do: encode(data)
  def quote(data) when is_list(data) do
    :binary.bin_to_list(encode(:unicode.characters_to_binary(data)))
  end

  defp encode(data) when is_binary(data) do
    case :unicode.characters_to_binary(data) do
      binary when is_binary(binary) -> binary |> escape([]) |> finish()
      {_, _, bad} -> throw({:error, :invalid_input, bad})
    end
  end

  defp escape(<<>>, acc), do: acc
  defp escape(<<byte, rest::binary>>, acc)
       when byte in ?a..?z or byte in ?A..?Z or byte in ?0..?9 or byte in [?-, ?., ?_, ?~] do
    escape(rest, [byte | acc])
  end
  defp escape(<<byte, rest::binary>>, acc) do
    escape(rest, [hex(rem(byte, 16)), hex(div(byte, 16)), ?% | acc])
  end

  defp hex(n) when n < 10, do: ?0 + n
  defp hex(n), do: ?A + n - 10

  defp finish(bytes), do: :erlang.list_to_binary(:lists.reverse(bytes))

  def unquote(:unquote)(data) when is_binary(data) or is_list(data), do: decode(data)

  def percent_decode(data) when is_binary(data) or is_list(data), do: decode(data)
  def percent_decode(data) when is_map(data) do
    :maps.map(fn key, value ->
      case key do
        component when component in [:host, :path, :userinfo, :fragment, :query] ->
          case decode(value) do
            {:error, reason, bad} -> throw({:error, {:invalid, {key, {reason, bad}}}})
            result -> result
          end
        _ -> value
      end
    end, data)
  catch
    :throw, reason -> reason
  end

  # OTP throws on bad binary input but returns the error for chardata lists.
  defp decode(data) when is_binary(data), do: raw_decode(data)
  defp decode(data) when is_list(data) do
    :unicode.characters_to_list(raw_decode(:unicode.characters_to_binary(data)))
  catch
    :throw, reason -> reason
  end

  defp raw_decode(data) when is_binary(data) do
    binary = data |> scan([]) |> finish()
    case String.valid?(binary) do
      true -> binary
      _ -> throw({:error, :invalid_utf8, binary})
    end
  end

  # A short final percent escape is literal. Check UTF-8 after processing
  # all escapes so a later invalid hex pair takes precedence.
  defp scan(<<?%, high, low, rest::binary>>, acc) do
    h = digit(high)
    l = digit(low)
    case h < 0 or l < 0 do
      true -> throw({:error, :invalid_percent_encoding, <<?%, high, low>>})
      _ -> scan(rest, [h * 16 + l | acc])
    end
  end
  defp scan(<<byte, rest::binary>>, acc), do: scan(rest, [byte | acc])
  defp scan(<<>>, acc), do: acc

  defp digit(byte) when byte in ?0..?9, do: byte - ?0
  defp digit(byte) when byte in ?a..?f, do: byte - ?a + 10
  defp digit(byte) when byte in ?A..?F, do: byte - ?A + 10
  defp digit(_), do: -1

  # Form data differs from URI components. A space becomes +, * stays
  # literal and ~ is escaped. Binary fields can contain arbitrary bytes.
  def compose_query([]), do: []
  def compose_query(pairs) when is_list(pairs) do
    compose(pairs, [], false)
  catch
    :throw, error -> error
  end

  defp compose([], bytes, lists) do
    case lists do
      true -> :lists.reverse(bytes)
      _ -> finish(bytes)
    end
  end
  defp compose([{key, value} | tail], acc, lists) do
    bytes = form_escape(query_bytes(key), acc)
    pair =
      case value do
        true -> bytes
        _ -> form_escape(query_bytes(value), [?= | bytes])
      end
    next = if tail == [], do: pair, else: [?& | pair]
    compose(tail, next, lists or is_list(key) or is_list(value))
  end

  defp query_bytes(value) when is_binary(value), do: value
  defp query_bytes(value) when is_list(value) do
    case :unicode.characters_to_binary(value) do
      data when is_binary(data) -> data
      {_, _, [bad]} when is_binary(bad) -> throw({:error, :invalid_input, bad})
      {_, _, bad} -> throw({:error, :invalid_input, bad})
    end
  end
  defp query_bytes(value), do: throw({:error, :invalid_input, value})

  defp form_escape(<<>>, acc), do: acc
  defp form_escape(<<32, rest::binary>>, acc), do: form_escape(rest, [?+ | acc])
  defp form_escape(<<byte, rest::binary>>, acc)
       when byte in ?a..?z or byte in ?A..?Z or byte in ?0..?9 or byte in [?-, ?., ?_, ?*] do
    form_escape(rest, [byte | acc])
  end
  defp form_escape(<<byte, rest::binary>>, acc) do
    form_escape(rest, [hex(rem(byte, 16)), hex(div(byte, 16)), ?% | acc])
  end

  def dissect_query(input) when is_binary(input) or is_list(input) do
    binary = query_bytes(input)
    case binary do
      "" -> []
      _ ->
        for field <- :binary.split(binary, "&", [:global]) do
          case :binary.split(field, "=") do
            [key, value] -> {form_decode(key, input), form_decode(value, input)}
            [key] -> {form_decode(key, input), true}
          end
        end
    end
  catch
    :throw, error -> error
  end

  defp form_decode(bytes, input) do
    result = bytes |> form_scan([]) |> finish() |> references([])
    if is_list(input), do: :unicode.characters_to_list(result), else: result
  end

  defp form_scan(<<?%, a, b, rest::binary>> = bytes, acc) do
    high = digit(a)
    low = digit(b)
    if high < 0 or low < 0 do
      case :unicode.characters_to_list(bytes) do
        text when is_list(text) -> throw({:error, :invalid_percent_encoding, text})
        {_, _, bad} -> throw({:error, :invalid_input, bad})
      end
    else
      form_scan(rest, [high * 16 + low | acc])
    end
  end
  defp form_scan(<<?+, rest::binary>>, acc), do: form_scan(rest, [32 | acc])
  defp form_scan(<<byte, rest::binary>>, acc) when byte < 128, do: form_scan(rest, [byte | acc])
  defp form_scan(<<point::utf8, rest::binary>>, acc) do
    form_scan(rest, :lists.reverse(:binary.bin_to_list(<<point::utf8>>), acc))
  end
  defp form_scan(<<bad, _::binary>>, _), do: throw({:error, :invalid_character, [bad]})
  defp form_scan(<<>>, acc), do: acc

  # HTML decimal character references are recognized after percent
  # decoding. Reject malformed UTF-8 at the first undecodable byte.
  defp references(<<>>, acc), do: finish(acc)
  defp references(<<"&#", rest::binary>>, acc), do: reference(rest, 0, acc)
  defp references(<<byte, rest::binary>>, acc) when byte < 128, do: references(rest, [byte | acc])
  defp references(<<point::utf8, rest::binary>>, acc) do
    references(rest, :lists.reverse(:binary.bin_to_list(<<point::utf8>>), acc))
  end
  defp references(<<bad, _::binary>>, _), do: throw({:error, :invalid_input, [bad]})

  defp reference(<<?;, rest::binary>>, point, acc) do
    references(rest, :lists.reverse(:binary.bin_to_list(<<point::utf8>>), acc))
  end
  defp reference(<<digit, rest::binary>>, value, acc) when digit in ?0..?9 do
    reference(rest, value * 10 + digit - ?0, acc)
  end
  defp reference(<<bad, _::binary>>, _, _), do: throw({:error, :invalid_input, [bad]})

  # Keep percent escapes intact. Each component permits a different
  # subset of the reserved characters, even when the input is a charlist.
  def recompose(map) when is_map(map) do
    if :maps.is_key(:path, map) and uri_keys(:maps.keys(map)) do
      try do
        scheme = value(map, :scheme)
        user = value(map, :userinfo)
        host = value(map, :host)
        port = value(map, :port)
        path = Map.fetch!(map, :path)
        query = value(map, :query)
        fragment = value(map, :fragment)

        start = scheme_prefix(scheme)
        auth = authority(user, host)
        number = port_suffix(port, start, auth)
        suffix = uri_path(path, host)
        search = optional(query, "?", :query)
        hash = optional(fragment, "#", :fragment)
        uri = :erlang.iolist_to_binary([start, auth, number, suffix, search, hash])

        if is_list(scheme) or is_list(user) or is_list(host) or is_list(path) or
             is_list(query) or is_list(fragment) do
          :unicode.characters_to_list(uri)
        else
          uri
        end
      catch
        :throw, error -> error
      end
    else
      {:error, :invalid_map, map}
    end
  end

  defp value(map, key) do
    case :maps.find(key, map) do
      :error -> :absent
      {:ok, :absent} when key == :port -> :erlang.error(:badarg)
      {:ok, :absent} -> :erlang.error(:function_clause)
      {:ok, part} -> part
      _ -> :erlang.error(:badarg)
    end
  end

  defp uri_keys([]), do: true
  defp uri_keys([key | more])
       when key in [:scheme, :userinfo, :host, :port, :path, :query, :fragment],
       do: uri_keys(more)
  defp uri_keys(_), do: false

  defp scheme_prefix(:absent), do: ""
  defp scheme_prefix(text) when is_binary(text) or is_list(text) do
    bytes = :unicode.characters_to_binary(text)
    if bytes != "" and scheme_chars(bytes) do
      <<bytes::binary, ?:>>
    else
      throw({:error, :invalid_scheme, text})
    end
  end

  defp scheme_chars(""), do: true
  defp scheme_chars(<<c, rest::binary>>)
       when c in ?a..?z or c in ?A..?Z or c in ?0..?9 or c in [?+, ?-, ?.],
       do: scheme_chars(rest)
  defp scheme_chars(_), do: false

  defp authority(:absent, :absent), do: ""
  defp authority(user, host) do
    info = optional(user, "", :userinfo)
    at = if user != :absent and host != :absent, do: "@", else: ""
    address = address_bytes(host)
    <<"//", info::binary, at::binary, address::binary>>
  end

  defp address_bytes(:absent), do: ""
  defp address_bytes(host) when is_binary(host) or is_list(host) do
    case :unicode.characters_to_binary(host) do
      bytes when is_binary(bytes) ->
        if ipv6(bytes), do: <<?[, bytes::binary, ?]>>, else: component(bytes, :host)

      _ ->
        :erlang.error(:function_clause)
    end
  end

  defp port_suffix(:absent, _, _), do: ""
  defp port_suffix(port, "", "") when is_integer(port) or port == :undefined, do: :erlang.error(:function_clause)
  defp port_suffix(:undefined, _, _), do: ":"
  defp port_suffix(port, _, _) when is_integer(port), do: <<?:, :erlang.integer_to_binary(port)::binary>>
  defp port_suffix(_, _, _), do: :erlang.error(:badarg)

  defp uri_path(path, host) when is_binary(path) or is_list(path),
    do: path_bytes(component(path, :path), host)
  defp uri_path(_, :absent), do: :erlang.error(:function_clause)
  defp uri_path(_, _), do: :erlang.error(:badarg)

  defp path_bytes("", _), do: ""
  defp path_bytes(path, :absent), do: path
  defp path_bytes(<<?/, _::binary>> = path, _), do: path
  defp path_bytes(path, _), do: <<?/, path::binary>>

  defp optional(:absent, _, _), do: ""
  defp optional(text, prefix, kind) do
    data = component(text, kind)
    <<prefix::binary, data::binary>>
  end

  defp component(text, kind) when is_binary(text) or is_list(text) do
    case :unicode.characters_to_binary(text) do
      bytes when is_binary(bytes) -> encode_component(bytes, kind, [])
      {_, _, _} when is_list(text) -> :erlang.error(:function_clause)
      {_, _, bad} -> throw({:error, :invalid_input, bad})
      _ -> :erlang.error(:badarg)
    end
  end

  defp encode_component("", _, acc), do: finish(acc)
  defp encode_component(<<c, rest::binary>>, kind, acc) do
    if permitted(c, kind) do
      encode_component(rest, kind, [c | acc])
    else
      encode_component(rest, kind, [hex(rem(c, 16)), hex(div(c, 16)), ?% | acc])
    end
  end

  defp permitted(c, _) when c in ?a..?z or c in ?A..?Z or c in ?0..?9, do: true
  defp permitted(c, _) when c in [?-, ?., ?_, ?~, ?%, ?!, ?$, ?&, 39, 40, 41, ?*, ?+, 44, 59, ?=], do: true
  defp permitted(?:, kind), do: kind != :host
  defp permitted(c, kind) when c in [?@, ?/], do: kind in [:path, :query, :fragment]
  defp permitted(??, kind), do: kind in [:query, :fragment]
  defp permitted(_, _), do: false

  # Only a valid IPv6 literal gets brackets. A colon in a registered
  # name is ordinary input and needs escaping.
  defp ipv6(bytes) do
    case :binary.split(bytes, "%") do
      [address] -> ipv6_address(address)
      [address, _zone] -> scoped(address) and ipv6_address(address)
      _ -> false
    end
  end

  defp scoped(<<f, e, ?8, ?0, ?:, rest::binary>>) when f in [?F, ?f] and e in [?E, ?e],
    do: zone_prefix(rest)
  defp scoped(<<f, g, ?0, ?2, ?:, rest::binary>>) when f in [?F, ?f] and g in [?F, ?f],
    do: zone_prefix(rest)
  defp scoped(_), do: false

  defp zone_prefix(rest) do
    case :binary.split(rest, ":") do
      [word, _] when word in ["", "0", "00", "000", "0000"] ->
        :binary.match(rest, ".") == :nomatch
      _ ->
        false
    end
  end

  defp ipv6_address(bytes) do
    case :binary.split(bytes, "::", [:global]) do
      [all] -> groups(all, true) == 8
      [left, right] -> groups(left, false) + groups(right, true) < 8
      _ -> false
    end
  end

  defp groups("", _), do: 0
  defp groups(bytes, final), do: fields(:binary.split(bytes, ":", [:global]), final, 0)
  defp fields([], _, n), do: n
  defp fields([word | more], final, n) do
    case word do
      <<c, rest::binary>> when byte_size(rest) <= 3 ->
        if digit(c) >= 0 and hexadecimal(rest), do: fields(more, final, n + 1), else: 9

      _ ->
        if final and more == [] and ipv4(word), do: n + 2, else: 9
    end
  end
  defp hexadecimal(""), do: true
  defp hexadecimal(<<c, rest::binary>>), do: digit(c) >= 0 and hexadecimal(rest)

  defp ipv4(bytes) do
    case :binary.split(bytes, ".", [:global]) do
      [a, b, c, d] -> octet(a) and octet(b) and octet(c) and octet(d)
      _ -> false
    end
  end
  defp octet(<<a>>) when a in ?0..?9, do: true
  defp octet(<<a, b>>) when a in ?1..?9 and b in ?0..?9, do: true
  defp octet(<<a, b, c>>) when a in ?1..?2 and b in ?0..?9 and c in ?0..?9,
    do: a < ?2 or b < ?5 or (b == ?5 and c <= ?5)
  defp octet(_), do: false

  def parse(text) when is_binary(text) or is_list(text) do
    parse_bytes(:unicode.characters_to_binary(text), is_list(text))
  end

  defp parse_bytes(bytes, lists) when is_binary(bytes) do
    {main, fragment} = separate(bytes, "#")
    {base, query} = separate(main, "?")
    {scheme, rest} = scheme_part(base)
    try do
      reference_parts(rest, {scheme, query, fragment, lists})
    catch
      :throw, reason ->
        # If an absolute URI fails to parse, OTP retries as a relative
        # reference. Its first component cannot contain the scheme colon.
        if scheme == :absent, do: {:error, :invalid_uri, reason}, else: {:error, :invalid_uri, [?:]}
    end
  end

  defp separate(bytes, delimiter) do
    case :binary.split(bytes, delimiter) do
      [left, right] -> {left, right}
      _ -> {bytes, :absent}
    end
  end

  defp scheme_part(<<c, _::binary>> = base) when c in ?a..?z or c in ?A..?Z do
    case :binary.split(base, ":") do
      [name, rest] ->
        if scheme_chars(name), do: {name, rest}, else: {:absent, base}

      _ ->
        {:absent, base}
    end
  end
  defp scheme_part(base), do: {:absent, base}

  defp reference_parts(<<"//", tail::binary>>, {_, query, fragment, lists} = context) do
    {bytes, more} = separate(tail, "/")
    path = if is_binary(more), do: <<?/, more::binary>>, else: ""
    delimiter = case {more, query, fragment} do
      {:absent, :absent, :absent} -> ""
      {:absent, :absent, _} -> [?#]
      {:absent, _, _} -> [??]
      _ -> [?/]
    end
    case :binary.split(bytes, "@") do
      [user, server] ->
        # OTP retries without userinfo if any later component fails.
        try do
          validate(user, :userinfo)
          items = [{:userinfo, output(user, lists)} | server_parts(server, lists, delimiter)]
          finish_parts(context, path, items)
        catch
          :throw, _ -> finish_parts(context, path, server_parts(bytes, lists, delimiter))
        end
      _ ->
        finish_parts(context, path, server_parts(bytes, lists, delimiter))
    end
  end
  defp reference_parts(rest, context), do: finish_parts(context, rest, [])

  defp finish_parts({scheme, query, fragment, lists}, path, authority) do
    check_path(path, scheme)
    entries = [{:path, output(path, lists)} | authority]
    entries = add_part(:scheme, scheme, lists, entries)
    entries = add_part(:query, query, lists, entries)
    collect_parts(add_part(:fragment, fragment, lists, entries), %{})
  end

  defp server_parts(<<?[, rest::binary>>, lists, delimiter) do
    {ip, suffix} = separate(rest, "]")
    ip_chars(ip)
    if suffix == :absent, do: throw(delimiter), else: :ok
    if not ipv6_address(ip), do: throw(:binary.bin_to_list(ip)), else: :ok
    # OTP continues scanning hexadecimal digits and dots after the
    # closing bracket. Only strip the bracket when it ends the host.
    {extra, port} = separate(suffix, ":")
    ip_chars(extra)
    host = if extra == "", do: ip, else: <<ip::binary, ?], extra::binary>>
    [{:host, output(host, lists)} | port_part(port)]
  end
  defp server_parts(bytes, lists, _) do
    {host, port} = separate(bytes, ":")
    validate(host, :host)
    [{:host, output(host, lists)} | port_part(port)]
  end

  defp ip_chars(""), do: :ok
  defp ip_chars(<<c::utf8, rest::binary>>) do
    if c in [?:, ?.] or digit(c) >= 0, do: ip_chars(rest), else: throw([c])
  end

  defp port_part(:absent), do: []
  defp port_part(port) when is_binary(port) do
    port_digits(port)
    [{:port, port}]
  end
  defp port_number(""), do: :undefined
  defp port_number(port) when is_binary(port) and byte_size(port) <= 5, do: :erlang.binary_to_integer(port)
  defp port_number(port), do: throw(port)
  defp port_digits(""), do: :ok
  defp port_digits(<<c, rest::binary>>) when c in ?0..?9, do: port_digits(rest)
  defp port_digits(<<bad::utf8, _::binary>>), do: throw([bad])

  defp check_path(path, :absent), do: validate(path, :relative)
  defp check_path(path, _), do: validate(path, :path)
  defp validate("", _), do: :ok
  defp validate(<<?/, rest::binary>>, :relative), do: validate(rest, :path)
  defp validate(<<c::utf8, rest::binary>>, :relative) do
    if c != ?: and permitted(c, :path), do: validate(rest, :relative), else: throw([c])
  end
  defp validate(<<c::utf8, rest::binary>>, kind) do
    if permitted(c, kind), do: validate(rest, kind), else: throw([c])
  end

  defp output(bytes, true), do: :binary.bin_to_list(bytes)
  defp output(bytes, false), do: bytes
  defp add_part(_, :absent, _, items), do: items
  defp add_part(kind, bytes, lists, items) when is_binary(bytes) do
    validate(bytes, kind)
    [{kind, output(bytes, lists)} | items]
  end

  defp collect_parts([], map), do: map
  defp collect_parts([{key, value} | more], map) when is_atom(key) do
    updated = case key do
      :scheme -> Map.put(map, :scheme, value)
      :userinfo -> Map.put(map, :userinfo, value)
      :host -> Map.put(map, :host, value)
      :port -> Map.put(map, :port, port_number(value))
      :path -> Map.put(map, :path, value)
      :query -> Map.put(map, :query, value)
      :fragment -> Map.put(map, :fragment, value)
      _ -> :erlang.error(:badarg)
    end
    collect_parts(more, updated)
  end
end
