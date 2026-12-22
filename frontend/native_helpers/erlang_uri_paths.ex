defmodule ExNative.Std.Erlang.UriPaths do
  @moduledoc false

  def normalize(uri) do
    case components(uri) do
      map when is_map(map) ->
        try do
          normalized(map)
        catch
          :throw, error -> error
        end

      {:error, kind, detail} ->
        {:error, kind, detail}

      _ ->
        :erlang.error(:badarg)
    end
  end

  defp components(map) when is_map(map), do: map
  defp components(text), do: :uri_string.parse(text)

  defp normalized(map) do
    scheme = lower_component(Map.get(map, :scheme))
    path = Map.get(map, :path)
    bytes = if path == nil, do: "", else: normalized_bytes(path, false)
    rooted = if path != nil and bytes == "" and scheme in ["http", "https"], do: "/", else: bytes
    normalized = Map.put(map, :path, matching_type(clean_path(rooted), path))
    normalized = normalize_field(normalized, :host)
    normalized = normalize_field(normalized, :userinfo)
    normalized = normalize_field(normalized, :query)
    normalized = normalize_field(normalized, :fragment)
    normalized = normalize_field(normalized, :scheme)
    port = Map.get(map, :port)

    if port == :undefined or default_port(scheme, port) do
      :uri_string.recompose(Map.delete(normalized, :port))
    else
      :uri_string.recompose(normalized)
    end
  end

  defp default_port("http", 80), do: true
  defp default_port("https", 443), do: true
  defp default_port("ftp", 21), do: true
  defp default_port("tftp", 69), do: true
  defp default_port("ssh", 22), do: true
  defp default_port("sftp", 22), do: true
  defp default_port(_, _), do: false

  defp lower_component(nil), do: ""
  defp lower_component(value), do: normalized_bytes(value, true)

  defp normalize_field(map, key) do
    case Map.fetch(map, key) do
      {:ok, value} ->
        bytes = normalized_bytes(value, key in [:scheme, :host])
        field = matching_type(bytes, value)
        case key do
          :host -> Map.put(map, :host, field)
          :userinfo -> Map.put(map, :userinfo, field)
          :scheme -> Map.put(map, :scheme, field)
          :query -> Map.put(map, :query, field)
          :fragment -> Map.put(map, :fragment, field)
          _ -> :erlang.error(:badarg)
        end

      _ ->
        map
    end
  end

  defp matching_type(bytes, input) when is_list(input), do: :unicode.characters_to_list(bytes)
  defp matching_type(bytes, _), do: bytes

  defp normalized_bytes(value, fold) when is_binary(value) or is_list(value) do
    case :unicode.characters_to_binary(value) do
      bytes when is_binary(bytes) -> normalize_bytes(bytes, fold, [])
      {_, _, bad} -> throw({:error, :invalid_input, bad})
      _ -> :erlang.error(:badarg)
    end
  end

  # Case folding precedes unescaping. An escaped upper-case character
  # in the host remains upper-case after its escape is removed.
  defp normalize_bytes("", _, acc), do: :erlang.list_to_binary(Enum.reverse(acc))
  defp normalize_bytes(<<?%, a, b, tail::binary>>, fold, acc) do
    first = nibble(a)
    last = nibble(b)
    byte = first * 16 + last
    next = cond do
      first < 0 or last < 0 ->
        throw({:error, :invalid_percent_encoding, <<?%, lower(a, fold), lower(b, fold)>>})
      byte in ?a..?z or byte in ?A..?Z or byte in ?0..?9 or byte in [?-, ?., ?_, ?~] ->
        [byte | acc]
      true ->
        [upper_hex(last), upper_hex(first), ?% | acc]
    end
    normalize_bytes(tail, fold, next)
  end
  defp normalize_bytes(<<c, rest::binary>>, fold, acc),
    do: normalize_bytes(rest, fold, [lower(c, fold) | acc])

  defp lower(c, true) when c in ?A..?Z, do: c + 32
  defp lower(c, _), do: c
  defp nibble(c) when c in ?0..?9, do: c - ?0
  defp nibble(c) when c in ?A..?F, do: c - ?A + 10
  defp nibble(c) when c in ?a..?f, do: c - ?a + 10
  defp nibble(_), do: -1
  defp upper_hex(n) when n < 10, do: n + ?0
  defp upper_hex(n), do: n - 10 + ?A

  # RFC 3986 section 5.2.4. Keep empty segments, including the final
  # slash left by a terminal dot or double dot.
  defp clean_path(path) do
    segments = :binary.split(path, "/", [:global])
    clean_start(segments)
  end

  defp clean_start([]), do: ""
  defp clean_start([dot | tail]) when dot in [".", ".."], do: clean_start(tail)
  defp clean_start([first | tail]), do: clean_segments(tail, [first])

  defp clean_segments([], stack), do: :erlang.iolist_to_binary(Enum.reverse(stack))
  defp clean_segments(["."], stack), do: clean_segments([], ["/" | stack])
  defp clean_segments(["." | rest], stack), do: clean_segments(rest, stack)
  defp clean_segments([".."], stack), do: clean_segments([], ["/" | pop_segment(stack)])
  defp clean_segments([".." | rest], stack), do: clean_segments(rest, pop_segment(stack))
  defp clean_segments([s | rest], stack), do: clean_segments(rest, [<<?/, s::binary>> | stack])
  defp pop_segment([]), do: []
  defp pop_segment([_ | tail]), do: tail

  def resolve(reference, base) do
    case components(reference) do
      relative when is_map(relative) ->
        if :maps.is_key(:scheme, relative) do
          resolved_path(relative)
        else
          case components(base) do
            absolute when is_map(absolute) -> inherit_parts(relative, absolute)
            {:error, kind, detail} -> {:error, kind, detail}
            _ -> :erlang.error(:badarg)
          end
        end
      {:error, kind, detail} -> {:error, kind, detail}
      _ -> :erlang.error(:badarg)
    end
  end

  defp inherit_parts(relative, base) do
    case Map.fetch(base, :scheme) do
      {:ok, scheme} ->
        if :maps.is_key(:host, relative) do
          resolved_path(Map.put(relative, :scheme, scheme))
        else
          resolve_relative(relative, Map.delete(base, :fragment))
        end

      _ ->
        {:error, :invalid_scheme, []}
    end
  end

  # Binary paths can lose invalid bytes when removing a dot segment.
  # Like OTP, validate the surviving bytes during recomposition. Lists
  # need conversion before splitting segments.
  defp resolved_path(map) do
    path = Map.get(map, :path, "")
    :uri_string.recompose(Map.put(map, :path, path_segments(path)))
  end

  defp path_segments(path) when is_binary(path), do: clean_path(path)
  defp path_segments(path) when is_list(path) do
    case :unicode.characters_to_binary(path) do
      bytes when is_binary(bytes) -> :unicode.characters_to_list(clean_path(bytes))
      {_, _, bad} -> throw({:error, :invalid_input, bad})
      _ -> :erlang.error(:badarg)
    end
  end

  # An empty reference path inherits the original path verbatim. An
  # explicit empty query still replaces the old query. Never inherit a
  # fragment, even when both path and query are absent.
  defp resolve_relative(relative, base) do
    path = Map.get(relative, :path, "")
    merged = case :erlang.iolist_to_binary(path) do
      "" ->
        if :maps.is_key(:path, base) or not :maps.is_key(:path, relative) do
          base
        else
          Map.put(base, :path, path)
        end

      <<?/, _::binary>> -> replace_path(base, path)
      data when is_binary(data) -> replace_path(base, merge_path(base, path))
      _ -> :erlang.error(:badarg)
    end
    queried = case Map.fetch(relative, :query) do
      {:ok, value} -> Map.put(merged, :query, value)
      _ -> merged
    end
    result = case Map.fetch(relative, :fragment) do
      {:ok, fragment} -> Map.put(queried, :fragment, fragment)
      _ -> queried
    end
    :uri_string.recompose(result)
  end

  defp replace_path(base, path) do
    map = Map.delete(base, :query)
    Map.put(map, :path, path_segments(path))
  end

  defp merge_path(base, path) do
    case Map.fetch(base, :path) do
      {:ok, original} ->
        bytes = :erlang.iolist_to_binary(original)
        if bytes == "" and :maps.is_key(:host, base) do
          absolute(path)
        else
          directory(original, path)
        end
      _ -> :erlang.error(:function_clause)
    end
  end

  defp absolute(path) when is_binary(path), do: <<?/, path::binary>>
  defp absolute(path) when is_list(path) do
    case :unicode.characters_to_list([?/, path]) do
      chars when is_list(chars) -> chars
      _ -> :erlang.error(:function_clause)
    end
  end

  defp directory(original, path) do
    case :string.split(original, "/", :trailing) do
      [prefix, _] ->
        case :unicode.characters_to_binary([prefix, ?/, path]) do
          data when is_binary(data) -> matching_type(data, path)
          _ -> :erlang.error(:function_clause)
        end
      _ -> path
    end
  end
end
