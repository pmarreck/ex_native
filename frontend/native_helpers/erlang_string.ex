defmodule ExNative.Std.Erlang.String do
  @moduledoc false

  def next_codepoint(chardata), do: :unicode_util.cp(chardata)
  def next_grapheme(chardata), do: :unicode_util.gc(chardata)

  # LF and CRLF are byte-aligned even when the preceding data is not
  # valid UTF-8. Do not decode the prefix or copy it once per newline.
  def chomp(data) when is_binary(data) do
    count = chomp_size(data, byte_size(data))
    :erlang.binary_part(data, 0, count)
  end

  def chomp(data), do: trim(data, :trailing, [[13, 10], 10])

  defp chomp_size(_data, 0), do: 0

  defp chomp_size(data, count) do
    case :binary.at(data, count - 1) do
      10 when count > 1 ->
        case :binary.at(data, count - 2) do
          13 -> chomp_size(data, count - 2)
          _ -> chomp_size(data, count - 1)
        end
      10 -> 0
      _ -> count
    end
  end

  def trim(data), do: trim(data, :both)

  # OTP uses Unicode Pattern_White_Space and treats CRLF as one cluster.
  def trim(data, direction),
    do: trim(data, direction, [[13, 10], 9, 10, 11, 12, 13, 32, 133, 8206, 8207, 8232, 8233])

  def trim(data, _direction, []), do: data
  def trim(data, :leading, separators), do: keep_original_empty_kind(data, drop_leading(data, separators))
  def trim(data, :trailing, separators), do: drop_trailing(data, separators)
  def trim(data, :both, separators), do: drop_trailing(trim(data, :leading, separators), separators)

  defp drop_leading(data, separators) do
    case next_grapheme(data) do
      [] -> []
      {:error, rest} -> :erlang.error({:badarg, rest})
      clusters when is_list(clusters) ->
        case :lists.member(:erlang.hd(clusters), separators) do
          true -> drop_leading(:erlang.tl(clusters), separators)
          false -> data
        end
    end
  end

  defp drop_trailing(data, separators) do
    case retained_count(data, separators, 0, 0) do
      :all -> data
      count when is_integer(count) -> slice(data, 0, count)
    end
  end

  # Remember the end of the last non-separator. Interior runs survive.
  defp retained_count(data, separators, seen, kept) do
    case next_grapheme(data) do
      [] when seen == kept -> :all
      [] -> kept
      {:error, rest} -> :erlang.error({:badarg, rest})
      clusters when is_list(clusters) ->
        tail = :erlang.tl(clusters)
        case :lists.member(:erlang.hd(clusters), separators) do
          true -> retained_count(tail, separators, seen + 1, kept)
          false -> retained_count(tail, separators, seen + 1, seen + 1)
        end
    end
  end

  def is_empty([]), do: true
  def is_empty(<<>>), do: true
  def is_empty([head | tail]), do: is_empty(head) and is_empty(tail)
  def is_empty(_), do: false

  # Preserve the OTP cluster representation. Single code points are
  # integers and multi-code-point graphemes remain lists.
  def to_graphemes(data), do: :lists.reverse(reverse(data))
  def reverse(data), do: reverse_clusters(data, [])

  defp reverse_clusters(data, acc) do
    case next_grapheme(data) do
      [] -> acc
      {:error, rest} -> :erlang.error({:badarg, rest})
      clusters when is_list(clusters) ->
        reverse_clusters(:erlang.tl(clusters), [:erlang.hd(clusters) | acc])
    end
  end

  def slice(data, start) when :erlang.andalso(is_integer(start), start >= 0),
    do: keep_original_empty_kind(data, discard_clusters(data, start))

  def slice(data, _start, 0) when is_binary(data), do: <<>>
  def slice(_data, _start, 0), do: []

  def slice(data, start, :infinity) when :erlang.andalso(is_integer(start), start >= 0),
    do: slice(data, start)

  def slice(data, start, count)
      when :erlang.andalso(:erlang.andalso(is_integer(start), start >= 0),
                          :erlang.andalso(is_integer(count), count > 0)) do
    suffix = slice(data, start)
    case suffix do
      bytes when is_binary(bytes) ->
        remaining = unconsumed_bytes(bytes, count)
        :erlang.binary_part(bytes, 0, byte_size(bytes) - remaining)
      chars when is_list(chars) ->
        collect_clusters(chars, count)
    end
  end

  defp keep_original_empty_kind(data, []) when is_binary(data), do: <<>>
  defp keep_original_empty_kind(_data, suffix), do: suffix

  defp discard_clusters(data, 0), do: data

  defp discard_clusters(data, count) when :erlang.orelse(is_list(data), is_binary(data)) do
    case next_grapheme(data) do
      [] -> []
      {:error, rest} -> :erlang.error({:badarg, rest})
      cluster_and_rest when is_list(cluster_and_rest) ->
        discard_clusters(:erlang.tl(cluster_and_rest), count - 1)
    end
  end

  defp collect_clusters(_data, 0), do: []

  defp collect_clusters(data, count) do
    case next_grapheme(data) do
      [] -> []
      {:error, rest} -> :erlang.error({:badarg, rest})
      cluster_and_rest when is_list(cluster_and_rest) ->
        suffix = collect_clusters(:erlang.tl(cluster_and_rest), count - 1)
        case :erlang.hd(cluster_and_rest) do
          point when is_integer(point) -> [point | suffix]
          points when is_list(points) -> prepend_cluster(points, suffix)
        end
    end
  end

  defp prepend_cluster([], suffix), do: suffix

  defp prepend_cluster(points, suffix) do
    case :erlang.hd(points) do
      point when is_integer(point) -> [point | prepend_cluster(:erlang.tl(points), suffix)]
    end
  end

  defp unconsumed_bytes(bytes, 0), do: byte_size(bytes)
  defp unconsumed_bytes(<<>>, _count), do: 0

  defp unconsumed_bytes(<<leading::utf8, rest::binary>>, count) do
    case rest do
      <<next::utf8, _::binary>>
        when :erlang.andalso(leading < 256, :erlang.andalso(leading != ?\r, next < 256)) ->
        unconsumed_bytes(rest, count - 1)
      _ ->
        continue_from_grapheme(next_grapheme([leading | rest]), count)
    end
  end

  defp unconsumed_bytes(invalid, _count), do: :erlang.error({:badarg, invalid})

  defp continue_from_grapheme([], _count), do: :erlang.error({:badmatch, []})

  defp continue_from_grapheme(cluster_and_rest, count) when is_list(cluster_and_rest) do
    case :erlang.tl(cluster_and_rest) do
      [] -> 0
      bytes when is_binary(bytes) -> continue_from_byte_boundary(bytes, count)
    end
  end

  defp continue_from_grapheme(failure, _count), do: :erlang.error({:badmatch, failure})

  defp continue_from_byte_boundary(bytes, count) do
    case next_codepoint(bytes) do
      [] -> 0
      {:error, tail} -> :erlang.error({:badarg, tail})
      point_and_rest when is_list(point_and_rest) -> unconsumed_bytes(bytes, count - 1)
    end
  end
end
