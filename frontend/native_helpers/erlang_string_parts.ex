defmodule ExNative.Std.Erlang.StringParts do
  @moduledoc false

  def split(text, pattern), do: split(text, pattern, :leading)
  def split(text, pattern, _) when pattern == [] or pattern == "", do: [text]

  def split(text, pattern, mode) when is_binary(text) and mode in [:leading, :trailing, :all] do
    bytes = :unicode.characters_to_binary(pattern)
    binary_parts(text, bytes, mode, [])
  end

  def split(text, pattern, mode) when is_list(text) and mode in [:leading, :trailing, :all] do
    points = :unicode.characters_to_list(pattern)
    parts(text, points, mode, [])
  end

  def replace(text, pattern, replacement, mode) do
    :lists.join(replacement, split(text, pattern, mode))
  end

  # A binary always produces binary fields. Keep the untouched suffix
  # as bytes and avoid building a segmented accumulator for this case.
  # A nested empty pattern is nonempty until Unicode conversion.
  # It consumes no input, so it must never enter the split loop.
  defp binary_parts(text, "", _, _), do: [text]
  defp binary_parts(text, pattern, mode, done) when is_binary(pattern) do
    direction = if mode == :trailing, do: :trailing, else: :leading

    case :string.find(text, pattern, direction) do
      suffix when is_binary(suffix) ->
        before = :erlang.binary_part(text, 0, byte_size(text) - byte_size(suffix))
        skip = byte_size(pattern)
        rest = :erlang.binary_part(suffix, skip, byte_size(suffix) - skip)

        if mode == :all do
          binary_parts(rest, pattern, mode, [before | done])
        else
          [before, rest]
        end

      _ ->
        Enum.reverse([text | done])
    end
  end

  defp parts(text, [], _, _), do: [text]
  defp parts([bytes], pattern, _, _) when is_binary(bytes) and not is_list(pattern),
    do: :erlang.error(:badarg)
  defp parts(text, pattern, mode, done) when is_list(pattern) do
    case select_part(text, pattern, mode, done) do
      {:remainder, rest} ->
        Enum.reverse([rest | done])

      :nomatch ->
        Enum.reverse([text | done])

      {before, rest} when mode == :all and (is_binary(rest) or is_list(rest)) ->
        parts(rest, pattern, mode, [before | done])

      {before, rest} ->
        [before, rest]

      _ ->
        :erlang.error(:badarg)
    end
  end

  # A negative result counts overlapping matches. A positive result
  # means the scan ended before it found the requested match.
  # Zero starts the count. Each hit subtracts one. Replay with
  # the positive count to collect only the final prefix.
  defp select_part(text, pattern, :trailing, _) do
    result = cut(text, pattern, :trailing, [], 0)

    case result do
      0 -> :nomatch
      count when is_integer(count) -> cut(text, pattern, :trailing, [], -count)
      _ -> result
    end
  end

  defp select_part(text, pattern, mode, done) do
    direction = if done == [], do: mode, else: :remainder
    result = cut(text, pattern, direction, [], 1)
    if result == 1, do: :nomatch, else: result
  end

  defp cut(text, pattern, mode, seen, hits) when is_binary(text) do
    direction = if mode == :trailing, do: :trailing, else: :leading

    case :string.find(text, pattern, direction) do
      :nomatch when mode == :remainder ->
        {:remainder, binary_prefix(seen, text, mode)}

      :nomatch ->
        hits

      suffix when is_binary(suffix) ->
        size = byte_size(text) - byte_size(suffix)

        {binary_prefix(seen, :erlang.binary_part(text, 0, size), mode),
         :string.prefix(suffix, pattern)}

      _ ->
        :erlang.error(:badarg)
    end
  end

  defp cut([], _, :remainder, seen, _), do: {:remainder, pack(seen)}
  defp cut([], _, _, _, hits), do: hits

  defp cut([bytes | more], [first | _] = pattern, mode, seen, hits) when is_binary(bytes) do
    segment(bytes, more, pattern, <<first::utf8>>, mode, seen, hits, 0)
  end

  defp cut(text, [first | _] = pattern, mode, seen, hits) when is_list(text) do
    case :unicode_util.cp(text) do
      [] when mode == :remainder ->
        {:remainder, pack(seen)}

      [] ->
        hits

      [point | tail] ->
        match = if point == first, do: :string.prefix(text, pattern), else: :nomatch

        case match do
          :nomatch ->
            cut(tail, pattern, mode, [point | seen], hits)

          _ when hits != 1 ->
            cut(tail, pattern, mode, [point | seen], hits - 1)

          _ ->
            {pack(seen), match}
        end

      _ ->
        :erlang.error(:badarg)
    end
  end

  # Split at the original byte boundaries so unmatched segments keep
  # their shape. A trailing search must also consider overlapping matches.
  defp segment(bytes, more, pattern, start, mode, seen, hits, offset) do
    remaining = :erlang.binary_part(bytes, offset, byte_size(bytes) - offset)

    case :binary.match(remaining, start) do
      :nomatch ->
        cut(more, pattern, mode, [bytes | seen], hits)

      {skip, size} ->
        at = offset + skip
        suffix = :erlang.binary_part(bytes, at, byte_size(bytes) - at)
        rest = :string.prefix([suffix | more], pattern)

        case rest do
          :nomatch ->
            advance =
              case more do
                [] ->
                  at + size

                _ ->
                  [_ | tail] = :unicode_util.gc(suffix)
                  byte_size(bytes) - byte_size(tail)
              end

            segment(bytes, more, pattern, start, mode, seen, hits, advance)

          _ when hits != 1 ->
            segment(bytes, more, pattern, start, mode, seen, hits - 1, at + size)

          _ ->
            {prefix(seen, bytes, at), rest}
        end

      _ ->
        :erlang.error(:badarg)
    end
  end

  defp binary_prefix([], part, _), do: part

  defp binary_prefix([point], part, :trailing) when is_integer(point),
    do: <<point::utf8, part::binary>>

  defp binary_prefix(seen, "", :trailing), do: pack(seen)
  defp binary_prefix(seen, part, :trailing), do: [pack(seen), part]
  defp binary_prefix(seen, part, _), do: pack([part | seen])

  defp prefix([], text, size) when size > 0, do: :erlang.binary_part(text, 0, size)
  defp prefix(seen, _, 0), do: pack(seen)
  defp prefix(seen, text, size), do: pack([:erlang.binary_part(text, 0, size) | seen])
  defp pack([text]) when is_binary(text), do: text
  defp pack(seen), do: Enum.reverse(seen)

  def lexemes([], _), do: []
  def lexemes(text, []), do: [text]

  def lexemes(text, separators) when is_binary(text) and is_list(separators) do
    tokens(text, separators, text, [])
  end

  def lexemes(text, separators) when is_list(text) and is_list(separators) do
    gather(text, separators, [])
  end

  defp tokens("", _, word, done), do: Enum.reverse(emit(word, done))

  defp tokens(<<point::utf8, rest::binary>> = bytes, separators, word, done) do
    if candidate(point, separators) do
      [cluster | tail] = :unicode_util.gc(bytes)

      if not is_binary(tail), do: :erlang.error(:badarg), else: :ok

      if :lists.member(cluster, separators) do
        part = :erlang.binary_part(word, 0, byte_size(word) - byte_size(bytes))
        tokens(tail, separators, tail, emit(part, done))
      else
        tokens(tail, separators, word, done)
      end
    else
      tokens(rest, separators, word, done)
    end
  end

  # OTP checks the beginning of a word, then searches for separators
  # in the original bytes. Do not reject malformed bytes inside a word.
  defp tokens(invalid, _, invalid, _), do: :erlang.error({:badarg, invalid})

  defp tokens(<<_, rest::binary>>, separators, word, done),
    do: tokens(rest, separators, word, done)

  defp emit("", done), do: done
  defp emit(word, done), do: [word | done]

  # Finish one token at a time. Its output layout must not influence how
  # a later segment of the input is consumed.
  defp gather([], _, done), do: Enum.reverse(done)
  defp gather("", _, done), do: Enum.reverse(done)

  defp gather(text, separators, done) when is_list(text) or is_binary(text) do
    case scan(text, separators, []) do
      {:last, final} -> Enum.reverse(done) ++ final
      {[], tail} -> gather(tail, separators, done)
      {[word], tail} -> gather(tail, separators, [word | done])
      _ -> :erlang.error(:badarg)
    end
  end

  defp scan([], _, seen), do: {:last, commit(seen)}

  defp scan(bin, separators, seen) when is_binary(bin) do
    field(bin, [], separators, seen, true)
  end

  defp scan([empty | more], separators, []) when empty == "" do
    scan(more, separators, [])
  end

  defp scan([bin | more], separators, seen) when is_binary(bin) do
    field(bin, more, separators, seen, false)
  end

  defp scan(text, separators, seen) when is_list(text) do
    case :unicode_util.cp(text) do
      [] ->
        {:last, commit(seen)}

      [point | rest] ->
        if candidate(point, separators) do
          [cluster | tail] = :unicode_util.gc(text)

          if :lists.member(cluster, separators) do
            {commit(seen), tail}
          else
            scan(tail, separators, keep(cluster, seen))
          end
        else
          scan(rest, separators, [point | seen])
        end

      {:error, bad} ->
        :erlang.error({:case_clause, {:error, bad}})

      _ ->
        :erlang.error(:badarg)
    end
  end

  defp candidate(_, []), do: false
  defp candidate(point, [first | _]) when first == point, do: true
  defp candidate(point, [[first | _] | _]) when first == point, do: true
  defp candidate(point, [_ | rest]), do: candidate(point, rest)

  defp after_cluster(point, rest) when is_integer(point), do: rest
  defp after_cluster([_ | pending], rest), do: advance(pending, rest)
  defp advance([], text), do: text

  defp advance([_ | pending], text) do
    [_ | tail] = :unicode_util.cp(text)
    advance(pending, tail)
  end

  defp keep(point, seen) when is_integer(point), do: [point | seen]
  defp keep(cluster, seen), do: :lists.reverse(cluster, seen)

  # Locating a separator only depends on the input. Keep the output
  # accumulator out of the byte scan so it can share that code.
  defp field(word, more, separators, seen, terminal) do
    if seen == [], do: check_start(word), else: :ok

    case words(word, more, separators) do
      :none when terminal ->
        {:last, complete(seen, word)}

      :none when more == [] ->
        {:last, commit([word | seen])}

      :none ->
        scan(more, separators, [word | seen])

      {size, tail} ->
        part = :erlang.binary_part(word, 0, byte_size(word) - size)
        {complete(seen, part), tail}

      _ ->
        :erlang.error(:badarg)
    end
  end

  defp words("", _, _), do: :none

  defp words(<<point::utf8, next::binary>> = bytes, more, separators) do
    if candidate(point, separators) do
      text = if more == [], do: bytes, else: [bytes | more]
      [cluster | _] = :unicode_util.gc(text)

      if :lists.member(cluster, separators) do
        tail = after_cluster(cluster, if(more == [], do: next, else: [next | more]))
        {byte_size(bytes), tail}
      else
        [_ | resume] = :unicode_util.gc(bytes)
        words(resume, more, separators)
      end
    else
      words(next, more, separators)
    end
  end

  defp words(<<_, rest::binary>>, more, separators), do: words(rest, more, separators)

  defp check_start(""), do: :ok
  defp check_start(<<_::utf8, _::binary>>), do: :ok
  defp check_start(invalid), do: :erlang.error({:badarg, invalid})

  defp complete([], ""), do: []
  defp complete([], word), do: [word]
  defp complete([point], word) when is_integer(point), do: [<<point::utf8, word::binary>>]
  defp complete(seen, ""), do: [Enum.reverse(seen)]
  defp complete(seen, word), do: [[Enum.reverse(seen), word]]
  defp commit([]), do: []
  defp commit([word]) when is_binary(word), do: [word]
  defp commit(seen), do: [Enum.reverse(seen)]
end
