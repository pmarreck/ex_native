defmodule ExNative.Std.Erlang.String do
  @moduledoc false

  # OTP and Elixir ship distinct Unicode releases. Keep the binary
  # transforms on OTP's tables, including full default case folding.
  @compile {:no_warn_undefined, [{:exnative_bif, :otp_upper, 1},
                                  {:exnative_bif, :otp_lower, 1},
                                  {:exnative_bif, :otp_fold, 1}]}
  def uppercase(data), do: converted(data, :upper)
  def lowercase(data), do: converted(data, :lower)
  def casefold(data), do: converted(data, :fold)

  defp converted(data, operation) when is_binary(data) or is_list(data) do
    case :unicode.characters_to_binary(data) do
      text when is_binary(text) ->
        result =
          case operation do
            :upper -> :exnative_bif.otp_upper(text)
            :lower -> :exnative_bif.otp_lower(text)
            :fold -> :exnative_bif.otp_fold(text)
          end
        case is_list(data) do
          true -> :unicode.characters_to_list(result)
          _ -> result
        end
      {_, _, bad} -> :erlang.error({:badarg, bad})
    end
  end
  defp converted(data, _), do: :erlang.error({:badarg, data})

  def equal(left, right, false) when is_binary(left) and is_binary(right), do: left === right
  def equal(left, right, false), do: same_points(left, right)
  def equal(left, right, true) when left === right, do: true
  def equal(left, right, true), do: folded(left, right, [], [])

  defp same_points([], right), do: is_empty(right)
  defp same_points(left, right) do
    case {next_codepoint(left), next_codepoint(right)} do
      {[], []} -> true
      {[], [_ | _]} -> false
      {[_ | _], []} -> false
      {[a | rest], [b | tail]} when a == b -> same_points(rest, tail)
      {[_ | _], [_ | _]} -> false
      pair -> :erlang.error({:case_clause, pair})
    end
  end

  # Consume only as far as the first mismatch. A fold may expand a
  # character into several points, so each side has its own remainder.
  defp folded(left, right, lhs, rhs) do
    case {next_fold(left, lhs), next_fold(right, rhs)} do
      {:done, :done} -> true
      {{:error, _}, {:error, _}} when left === right -> true
      {{:error, bad}, _} -> :erlang.error({:badarg, bad})
      {_, {:error, bad}} -> :erlang.error({:badarg, bad})
      {{a, rest, more}, {b, tail, pending}} when a == b -> folded(rest, tail, more, pending)
      _ -> false
    end
  end

  defp next_fold(input, [first | more]), do: {first, input, more}
  defp next_fold(input, []) do
    case next_codepoint(input) do
      [] -> :done
      {:error, bad} -> {:error, bad}
      [point | rest] when is_integer(point) and point in ?A..?Z -> {point + 32, rest, []}
      [point | rest] when is_integer(point) and point < 128 -> {point, rest, []}
      [point | rest] ->
        [first | more] = casefold([point])
        {first, rest, more}
    end
  end

  # OTP compares code points up to the last one, which must consume
  # a whole grapheme. Preserve the original segmentation in the tail.
  def prefix(data, pattern), do: strip(data, :unicode.characters_to_list(pattern))
  defp strip(data, []), do: data
  defp strip(data, [last]) do
    case next_grapheme(data) do
      [point | rest] when point == last -> rest
      _ -> :nomatch
    end
  end
  defp strip(data, [point | more]) do
    case next_codepoint(data) do
      [first | rest] when first == point -> strip(rest, more)
      _ -> :nomatch
    end
  end

  # The shape of the returned chardata is observable, including empty
  # padding and the odd point after the final group for centered text.
  def pad(data, width, :leading, fill) do
    [:lists.duplicate(padding(data, width), fill), data]
  end
  def pad(data, width, :trailing, fill) do
    [data | :lists.duplicate(padding(data, width), fill)]
  end
  def pad(data, width, :both, fill) do
    count = padding(data, width)
    side = :lists.duplicate(div(count, 2), fill)
    if rem(count, 2) == 0 do
      [side, data, side]
    else
      [side, data, side, fill]
    end
  end
  defp padding(data, width), do: max(0, width - :string.length(data))

  def find(data, pattern), do: find(data, pattern, :leading)
  def find(data, pattern, _) when pattern == [] or pattern == "", do: data
  def find(data, pattern, direction) when direction in [:leading, :trailing] do
    case :unicode.characters_to_list(pattern) do
      [_ | _] = points ->
        bytes = :unicode.characters_to_binary(points)
        search(data, points, bytes, direction, :nomatch)
      _ -> invalid_pattern(data)
    end
  end

  defp invalid_pattern([bytes | more]) when is_binary(bytes) and more != [],
    do: :erlang.error(:function_clause)
  defp invalid_pattern(_), do: :erlang.error(:badarg)

  # Byte search can skip malformed bytes before the first match. Resume
  # one byte after each candidate to keep overlapping trailing matches.
  defp search(data, points, bytes, direction, found) when is_binary(data) do
    case :binary.match(data, bytes) do
      :nomatch -> found
      {offset, _} ->
        part = :erlang.binary_part(data, offset, byte_size(data) - offset)
        <<_, rest::binary>> = part
        case strip(part, points) do
          :nomatch -> search(rest, points, bytes, direction, found)
          _ when direction == :leading -> part
          _ -> search(rest, points, bytes, direction, part)
        end
    end
  end
  # A candidate can extend across binary segments. With a continuation,
  # OTP advances past the candidate grapheme even if the prefix failed.
  defp search([part | more], [first | _] = points, bytes, direction, found)
      when is_binary(part) and more != [] do
    case :binary.match(part, <<first::utf8>>) do
      :nomatch -> search(more, points, bytes, direction, found)
      {offset, _} ->
        suffix = :erlang.binary_part(part, offset, byte_size(part) - offset)
        candidate = [suffix | more]
        case strip(candidate, points) do
          :nomatch ->
            [_ | rest] = next_grapheme(suffix)
            search([rest | more], points, bytes, direction, found)
          _ when direction == :leading -> candidate
          _ ->
            [_ | tail] = next_grapheme(candidate)
            search(tail, points, bytes, direction, candidate)
        end
    end
  end
  defp search([<<>> | rest], points, bytes, direction, found) do
    search(rest, points, bytes, direction, found)
  end
  defp search(data, points, bytes, direction, found) do
    case next_codepoint(data) do
      [] -> found
      {:error, bad} -> :erlang.error({:badarg, bad})
      [_ | rest] ->
        tail = search_tail(data, rest)
        case strip(data, points) do
          :nomatch -> search(tail, points, bytes, direction, found)
          _ when direction == :leading -> data
          _ when is_list(data) and is_binary(hd(data)) ->
            [_ | after_match] = next_grapheme(data)
            search(after_match, points, bytes, direction, data)
          _ -> search(tail, points, bytes, direction, data)
        end
    end
  end
  defp search_tail([part], rest) when is_binary(part) and is_binary(rest), do: [rest]
  defp search_tail(_, rest), do: rest

  def next_codepoint(chardata), do: :unicode_util.cp(chardata)
  def next_grapheme(chardata), do: :unicode_util.gc(chardata)

  # OTP scans whole graphemes from the numeric alphabet before
  # parsing a signed integer. In particular a digit joined to a
  # combining mark is not a digit, and a later sign starts the tail.
  def to_integer(data) when is_binary(data) or is_list(data) do
    case number_prefix(data, [], false) do
      :badarg -> {:error, :badarg}
      {prefix, rest} ->
        case Integer.parse(prefix) do
          :error -> {:error, :no_integer}
          {n, extra} -> number_result(data, n, extra, prefix, rest)
        end
    end
  catch
    :error, _ -> {:error, :badarg}
  end
  def to_integer(_), do: {:error, :badarg}

  defp number_prefix(<<>>, acc, _checked), do: number_done(acc, <<>>)
  defp number_prefix([<<>> | tail], acc, checked) do
    if checked or valid_suffix(tail) do
      number_prefix(tail, acc, true)
    else
      :badarg
    end
  end
  defp number_prefix(input, acc, checked) do
    case next_grapheme(input) do
      [] -> number_done(acc, [])
      {:error, _} -> :badarg
      [point | tail] when is_integer(point) and
          (point == 43 or point == 45 or (point >= 48 and point <= 57)) ->
        case input do
          [bytes] when is_binary(bytes) and is_binary(tail) -> number_prefix([tail], [point | acc], checked)
          _ -> number_prefix(tail, [point | acc], checked)
        end
      _ -> number_done(acc, input)
    end
  end

  defp number_result(data, n, extra, prefix, _rest) when is_binary(data) do
    used = byte_size(prefix) - byte_size(extra)
    {n, :erlang.binary_part(data, used, byte_size(data) - used)}
  end
  defp number_result(_data, n, extra, _prefix, rest) do
    {n, :lists.reverse(:lists.reverse(:erlang.binary_to_list(extra)), rest)}
  end

  defp number_done(acc, rest), do: {:erlang.iolist_to_binary(:lists.reverse(acc)), rest}

  # Once a binary segment has been exhausted, OTP locates the split
  # by comparing the remaining character data. A bare binary suffix
  # can be retained without decoding its unused bytes.
  defp valid_suffix([<<>> | tail]), do: valid_suffix(tail)
  defp valid_suffix([[] | tail]), do: valid_suffix(tail)
  defp valid_suffix(bytes) when is_binary(bytes), do: true
  defp valid_suffix([one]) when is_binary(one), do: true
  defp valid_suffix([one]) when is_list(one), do: valid_suffix(one)
  defp valid_suffix(rest), do: valid_segments(rest)

  defp valid_segments([]), do: true
  defp valid_segments([n | tail]) when is_integer(n), do: valid_segments(tail)
  defp valid_segments(data) when is_binary(data) or is_list(data) do
    case next_codepoint(data) do
      [] -> true
      {:error, _} -> false
      [_ | tail] -> valid_segments(tail)
    end
  end

  # LF and CRLF are byte-aligned even when the preceding data is not
  # valid UTF-8. Do not decode the prefix or copy it once per newline.
  def chomp(data) when is_binary(data) do
    count = chomp_size(data, byte_size(data))
    :erlang.binary_part(data, 0, count)
  end

  def chomp(data), do: drop_trailing(data, [[13, 10], 10])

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
  def trim(data, :leading, separators), do: leading(data, separators)
  def trim(data, :trailing, separators), do: drop_trailing(data, separators)
  def trim(data, :both, separators), do: drop_trailing(leading(data, separators), separators)

  defp leading(data, separators), do: drop_leading(data, separators)

  # A binary segment in a list stays wrapped until exhausted. A
  # grapheme spanning two segments can leave a bare binary instead.
  defp drop_leading(<<>>, _), do: <<>>
  defp drop_leading([<<>> | tail], separators), do: drop_leading(tail, separators)
  defp drop_leading([bytes | tail] = data, separators) when is_binary(bytes) do
    case next_grapheme(data) do
      {:error, _} -> :erlang.error({:badarg, bytes})
      clusters when is_list(clusters) ->
        if :lists.member(:erlang.hd(clusters), separators) do
          suffix = :erlang.tl(clusters)
          if tail == [] and is_binary(suffix) do
            drop_leading([suffix], separators)
          else
            drop_leading(suffix, separators)
          end
        else
          data
        end
    end
  end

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

  # Traverse ordinary code points in tail position. A separator or a
  # nested list needs grapheme handling because OTP can carry a binary
  # continuation as a list element after a single grapheme.
  defp drop_trailing(data, separators), do: scan_tail(data, separators, [])

  defp scan_tail([], _separators, acc), do: Enum.reverse(acc)
  defp scan_tail(bytes, separators, acc) when is_binary(bytes) do
    {size, _, _} = scan_bytes(bytes, [], separators, 0, 0, false)
    :lists.reverse(acc, :erlang.binary_part(bytes, 0, size))
  end
  defp scan_tail([point | tail] = data, separators, acc) when is_integer(point) do
    if starts_separator(point, separators) do
      scan_cluster(data, separators, acc)
    else
      scan_tail(tail, separators, [point | acc])
    end
  end
  defp scan_tail([bytes | tail], separators, acc) when is_binary(bytes) do
    {size, extra, rest} = scan_bytes(bytes, tail, separators, 0, 0, false)
    suffix = scan_tail(rest, separators, [])
    result = if size < byte_size(bytes) do
      if is_empty(suffix) do
        :erlang.binary_part(bytes, 0, size)
      else
        # An interior separator crosses back into character data.
        # OTP checks the next code point even if no mark crossed over.
        case next_codepoint(rest) do
          {:error, _} = error -> :erlang.error({:case_clause, error})
          _ -> join_part(bytes, join_part(extra, suffix))
        end
      end
    else
      join_part(bytes, suffix)
    end
    :lists.reverse(acc, result)
  end
  defp scan_tail(data, separators, acc), do: scan_cluster(data, separators, acc)

  defp join_part([], suffix), do: suffix
  defp join_part(part, []), do: part
  defp join_part(<<>>, suffix), do: suffix
  defp join_part(part, suffix), do: [part | suffix]

  defp starts_separator(_point, []), do: false
  defp starts_separator(point, [point | _]), do: true
  defp starts_separator(point, [[point | _] | _]), do: true
  defp starts_separator(point, [_ | more]), do: starts_separator(point, more)

  defp scan_cluster(data, separators, acc) do
    case next_grapheme(data) do
      [] -> Enum.reverse(acc)
      clusters when is_list(clusters) ->
        first = :erlang.hd(clusters)
        suffix = scan_tail(:erlang.tl(clusters), separators, [])
        if :lists.member(first, separators) and is_empty(suffix) do
          Enum.reverse(acc)
        else
          case suffix do
            <<>> -> :lists.reverse(acc, prepend_nested(first, []))
            bytes when is_binary(bytes) -> :lists.reverse(acc, [first, bytes])
            _ -> :lists.reverse(acc, prepend_nested(first, suffix))
          end
        end
    end
  end

  defp prepend_nested(point, tail) when is_integer(point), do: [point | tail]
  defp prepend_nested(points, tail), do: prepend_cluster(points, tail)

  # Scan a binary segment once. Only a possible separator requires
  # a grapheme lookup. Preserve unexamined bytes, even malformed ones.
  defp scan_bytes(<<>>, tail, _seps, _offset, kept, _pending), do: {kept, [], tail}
  defp scan_bytes(<<cp::utf8, rest::binary>> = bytes, tail, seps, offset, kept, _pending) do
    next = offset + byte_size(bytes) - byte_size(rest)
    if starts_separator(cp, seps) do
      clusters = next_grapheme([bytes | tail])
      first = :erlang.hd(clusters)
      if :lists.member(first, seps) do
        case first do
          point when is_integer(point) -> scan_bytes(rest, tail, seps, next, kept, true)
          points -> skip_marks(:erlang.tl(points), rest, tail, seps, next, kept, :erlang.tl(clusters))
        end
      else
        scan_bytes(rest, tail, seps, next, next, false)
      end
    else
      scan_bytes(rest, tail, seps, next, next, false)
    end
  end
  defp scan_bytes(invalid, _tail, _seps, _offset, _kept, true), do: :erlang.error({:badarg, invalid})
  defp scan_bytes(<<_, rest::binary>>, tail, seps, offset, _kept, false),
    do: scan_bytes(rest, tail, seps, offset + 1, offset + 1, false)

  defp skip_marks([], bytes, tail, seps, offset, kept, _suffix),
    do: scan_bytes(bytes, tail, seps, offset, kept, true)
  defp skip_marks(points, <<>>, _tail, _seps, _offset, kept, suffix),
    do: {kept, points, suffix}
  defp skip_marks([_ | points], <<_::utf8, rest::binary>> = bytes, tail, seps, offset, kept, suffix),
    do: skip_marks(points, rest, tail, seps, offset + byte_size(bytes) - byte_size(rest), kept, suffix)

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
