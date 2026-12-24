Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.ErlangBinary do
  import Kernel, except: [and: 2, if: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, if: 2, or: 2]

  @moduledoc false
  @invalid_options "  * 3rd argument: invalid options\n"
  @compile {:no_warn_undefined, {:exnative_bif, :binary_pattern_needles, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :binary_first_match, 4}}
  @compile {:no_warn_undefined, {:exnative_bif, :binary_all_matches, 4}}
  @compile {:no_warn_undefined, {:exnative_bif, :binary_split_all, 4}}
  @compile {:no_warn_undefined, {:exnative_bif, :binary_replace_all, 5}}
  @compile {:no_warn_undefined, {:exnative_bif, :argument_error, 1}}

  def at(binary, index)
      when is_binary(binary) and is_integer(index) and index >= 0 and index < byte_size(binary) do
    <<_::binary-size(^index), byte, _::binary>> = binary
    byte
  end

  def at(_, _), do: :erlang.error(:badarg)

  def first(binary) when is_binary(binary), do: at(binary, 0)
  def first(_), do: :erlang.error(:badarg)

  def last(binary) when is_binary(binary), do: at(binary, byte_size(binary) - 1)
  def last(_), do: :erlang.error(:badarg)

  def part(binary, {start, length}), do: part(binary, start, length)
  def part(_, _), do: :erlang.error(:badarg)

  def part(binary, start, length)
      when is_binary(binary) and is_integer(start) and is_integer(length),
      do: :erlang.binary_part(binary, start, length)

  def part(_, _, _), do: :erlang.error(:badarg)

  def bin_to_list(binary) when is_binary(binary), do: for(<<byte <- binary>>, do: byte)
  def bin_to_list(_), do: :erlang.error(:badarg)

  def bin_to_list(binary, {start, length}), do: bin_to_list(binary, start, length)
  def bin_to_list(_, _), do: :erlang.error(:badarg)

  def bin_to_list(binary, start, length), do: bin_to_list(part(binary, start, length))

  def binary_to_list(binary), do: bin_to_list(binary)

  def binary_to_list(binary, first, last)
      when is_binary(binary) and is_integer(first) and is_integer(last) and
             first >= 1 and last >= first and last <= byte_size(binary),
      do: bin_to_list(binary, first - 1, last - first + 1)

  def binary_to_list(_, _, _), do: :erlang.error(:badarg)

  def longest_common_prefix(binaries), do: common_length(binaries, :prefix)
  def longest_common_suffix(binaries), do: common_length(binaries, :suffix)

  defp common_length([first | rest], direction) when is_binary(first),
    do: common_length(rest, first, byte_size(first), direction)

  defp common_length(_, _), do: :erlang.error(:badarg)

  defp common_length([], _first, length, _direction), do: length

  defp common_length([binary | rest], first, length, :prefix) when is_binary(binary),
    do: common_length(rest, first, prefix_length(first, binary, length, 0), :prefix)

  defp common_length([binary | rest], first, length, :suffix) when is_binary(binary) do
    length = suffix_length(first, binary, byte_size(first) - 1, byte_size(binary) - 1, length, 0)
    common_length(rest, first, length, :suffix)
  end

  defp common_length(_, _, _, _), do: :erlang.error(:badarg)

  defp prefix_length(<<byte, left::binary>>, <<byte, right::binary>>, limit, matched)
       when matched < limit,
       do: prefix_length(left, right, limit, matched + 1)

  defp prefix_length(_, _, _, matched), do: matched

  defp suffix_length(left, right, left_idx, right_idx, limit, matched)
       when left_idx >= 0 and right_idx >= 0 and matched < limit do
    if at(left, left_idx) == at(right, right_idx) do
      suffix_length(left, right, left_idx - 1, right_idx - 1, limit, matched + 1)
    else
      matched
    end
  end

  defp suffix_length(_, _, _, _, _, matched), do: matched

  def encode_hex(binary), do: encode_hex(binary, :uppercase)

  def encode_hex(binary, :uppercase) when is_binary(binary), do: encode_hex_bytes(binary, ?A)
  def encode_hex(binary, :lowercase) when is_binary(binary), do: encode_hex_bytes(binary, ?a)
  def encode_hex(_, _), do: :erlang.error(:badarg)

  defp encode_hex_bytes(binary, letter) do
    for <<byte <- binary>>, into: <<>> do
      <<hex_digit(div(byte, 16), letter), hex_digit(rem(byte, 16), letter)>>
    end
  end

  defp hex_digit(nibble, _letter) when nibble < 10, do: ?0 + nibble
  defp hex_digit(nibble, letter), do: letter + nibble - 10

  def decode_hex(binary) when is_binary(binary) and rem(byte_size(binary), 2) == 0 do
    for <<high, low <- binary>>, into: <<>> do
      <<hex_value(high) * 16 + hex_value(low)>>
    end
  end

  def decode_hex(bits) when is_bitstring(bits) and not is_binary(bits) and rem(byte_size(bits), 2) == 0,
    do: :erlang.error({:badmatch, bits})

  def decode_hex(_), do: :erlang.error(:badarg)

  defp hex_value(byte) when byte >= ?0 and byte <= ?9, do: byte - ?0
  defp hex_value(byte) when byte >= ?A and byte <= ?F, do: byte - ?A + 10
  defp hex_value(byte) when byte >= ?a and byte <= ?f, do: byte - ?a + 10
  defp hex_value(_), do: :erlang.error(:badarg)

  def encode_unsigned(value), do: encode_unsigned(value, :big)

  def encode_unsigned(value, :big) when is_integer(value) and value >= 0,
    do: IO.iodata_to_binary(unsigned_bytes(value, []))

  def encode_unsigned(value, :little) when is_integer(value) and value >= 0,
    do: IO.iodata_to_binary(:lists.reverse(unsigned_bytes(value, [])))

  def encode_unsigned(_, _), do: :erlang.error(:badarg)

  defp unsigned_bytes(value, bytes) when value < 256, do: [<<value>> | bytes]
  defp unsigned_bytes(value, bytes), do: unsigned_bytes(div(value, 256), [<<rem(value, 256)>> | bytes])

  def decode_unsigned(binary), do: decode_unsigned(binary, :big)

  def decode_unsigned(binary, :big) when is_binary(binary) do
    bits = bit_size(binary)
    <<value::unsigned-big-size(^bits)>> = binary
    value
  end

  def decode_unsigned(binary, :little) when is_binary(binary) do
    bits = bit_size(binary)
    <<value::unsigned-little-size(^bits)>> = binary
    value
  end

  def decode_unsigned(_, _), do: :erlang.error(:badarg)

  def join([], separator) when is_binary(separator), do: <<>>

  def join([binary | tail], separator) when is_binary(binary) and is_binary(separator),
    do: join_parts(tail, separator, [binary])

  def join(_, _), do: :erlang.error(:badarg)

  defp join_parts([], _separator, reversed), do: IO.iodata_to_binary(:lists.reverse(reversed))

  defp join_parts([binary | tail], separator, reversed) when is_binary(binary),
    do: join_parts(tail, separator, [binary, separator | reversed])

  defp join_parts(_, _, _), do: :erlang.error(:badarg)

  def match(binary, pattern), do: match(binary, pattern, [])

  def match(binary, pattern, options) do
    size = byte_size(binary)
    {start, finish} = bounds(options, size, {0, size})
    first_match(binary, alternatives(pattern), start, finish)
  catch
    _, _ -> search_error(binary, pattern, scope_error(options))
  end

  def matches(binary, pattern), do: matches(binary, pattern, [])

  def matches(binary, pattern, options) do
    size = byte_size(binary)
    {start, finish} = bounds(options, size, {0, size})
    :exnative_bif.binary_all_matches(binary, alternatives(pattern), start, finish)
  catch
    _, _ -> search_error(binary, pattern, scope_error(options))
  end

  def split(binary, pattern), do: split(binary, pattern, [])

  def split(binary, pattern, options) do
    split_parts(binary, pattern, options)
  catch
    _, _ -> search_error(binary, pattern, @invalid_options)
  end

  defp split_parts(binary, pattern, options) when is_binary(binary) and is_list(options) do
    alternatives = alternatives(pattern)
    size = byte_size(binary)
    {{start, finish}, global, trim} = split_options(options, size, {{0, size}, false, :keep})

    parts =
      if global do
        :exnative_bif.binary_split_all(binary, alternatives, start, finish)
      else
        case first_match(binary, alternatives, start, finish) do
          :nomatch -> [binary]
          {offset, length} -> halves(binary, offset, offset + length)
        end
      end

    trimmed(parts, trim)
  end

  # OTP names the options only if the other arguments are right.
  defp search_error(subject, pattern, options) do
    details = :erlang.iolist_to_binary([subject_error(subject), pattern_error(pattern)])
    :exnative_bif.argument_error(if details === "", do: options, else: details)
  end

  defp scope_error([{:scope, {start, length}}]) when is_integer(start) and is_integer(length),
    do: "  * 3rd argument: specified part is not wholly inside binary\n"

  defp scope_error(_), do: @invalid_options

  defp subject_error(subject) when is_binary(subject), do: ""

  defp subject_error(subject) when is_bitstring(subject),
    do: "  * 1st argument: is a bitstring (expected a binary)\n"

  defp subject_error(_), do: "  * 1st argument: not a binary\n"

  def replace(binary, pattern, replacement),
    do: replace_checked(binary, pattern, replacement, [], false)

  def replace(binary, pattern, replacement, options),
    do: replace_checked(binary, pattern, replacement, options, true)

  defp replace_checked(binary, pattern, replacement, options, include_options) do
    if not (is_binary(replacement) or is_function(replacement, 1)), do: :erlang.error(:badarg)
    {scope, global, insert} = replacement_options(options, {[], false, []})

    if global and insert === [] and is_binary(replacement) do
      replace_all(binary, pattern, replacement, scope)
    else
      hits =
        if global do
          matches(binary, pattern, scope)
        else
          case match(binary, pattern, scope) do
            :nomatch -> []
            position -> [position]
          end
        end

      replace_hits(binary, hits, replacement, insert)
    end
  catch
    :throw, :badopt -> replacement_error(binary, pattern, replacement, include_options, true)
    _, _ -> replacement_error(binary, pattern, replacement, include_options, false)
  end

  defp replace_all(binary, pattern, replacement, scope) when is_binary(binary) do
    size = byte_size(binary)
    {start, finish} = bounds(scope, size, {0, size})
    :exnative_bif.binary_replace_all(binary, alternatives(pattern), start, finish, replacement)
  end

  defp replacement_error(subject, pattern, replacement, include_options, bad_option) do
    first = subject_error(subject)
    second = pattern_error(pattern)
    third =
      if is_binary(replacement) or is_function(replacement, 1),
        do: "",
        else: "  * 3rd argument: not a valid replacement\n"

    details = :erlang.iolist_to_binary([first, second, third])
    options = if include_options and (bad_option or details === ""),
      do: "  * 4th argument: invalid options\n",
      else: ""

    :exnative_bif.argument_error(:erlang.iolist_to_binary([details, options]))
  end

  defp pattern_error(pattern) do
    alternatives(pattern)
    ""
  rescue
    ArgumentError -> "  * 2nd argument: not a valid pattern\n"
  end

  defp replacement_options([], state), do: state

  defp replacement_options([:global | options], {scope, _, insert}),
    do: replacement_options(options, {scope, true, insert})

  defp replacement_options([{:scope, {_, _}} = setting | options], {_, global, insert}),
    do: replacement_options(options, {[setting], global, insert})

  defp replacement_options([{:insert_replaced, offsets} | options], {scope, global, _}),
    do: replacement_options(options, {scope, global, offsets})

  defp replacement_options(_, _), do: throw(:badopt)

  def replace_matches(binary, hits, replacement) when is_binary(replacement),
    do: replace_parts(binary, hits, fn _ -> replacement end, 0, [])

  def replace_matches(binary, hits, callback) when is_function(callback, 1),
    do: replace_parts(binary, hits, callback, 0, [])

  defp replace_hits(binary, hits, callback, _insert) when is_function(callback, 1),
    do: replace_matches(binary, hits, callback)

  defp replace_hits(binary, hits, replacement, []) when is_binary(replacement),
    do: replace_matches(binary, hits, replacement)

  defp replace_hits(binary, [], _replacement, true), do: binary

  defp replace_hits(binary, hits, replacement, insert) when is_binary(replacement) do
    size = byte_size(replacement)
    offsets = if is_integer(insert), do: [insert], else: insert
    validated = checked_offsets(offsets, size, [])
    portions = replacement_slices(replacement, :lists.sort(validated), 0, [])
    replace_parts(binary, hits, fn hit -> interleave(portions, hit, []) end, 0, [])
  end

  defp replace_hits(_, _, _, _), do: :erlang.error(:badarg)

  defp checked_offsets([], _size, validated), do: validated

  defp checked_offsets([index | rest], size, validated)
       when is_integer(index) and index >= 0 and index <= size,
       do: checked_offsets(rest, size, [index | validated])

  defp checked_offsets(_, _, _), do: :erlang.error(:badarg)

  defp replacement_slices(binary, [], from, reversed) do
    trailing = part(binary, from, byte_size(binary) - from)
    :lists.reverse([trailing | reversed])
  end

  defp replacement_slices(binary, [offset | offsets], from, reversed) do
    piece = part(binary, from, offset - from)
    replacement_slices(binary, offsets, offset, [piece | reversed])
  end

  defp interleave([last], _hit, reversed), do: :lists.reverse([last | reversed])

  defp interleave([piece | rest], hit, reversed),
    do: interleave(rest, hit, [hit, piece | reversed])

  defp replace_parts(binary, [], _replacement, from, reversed) do
    trailing = part(binary, from, byte_size(binary) - from)
    :erlang.iolist_to_binary(:lists.reverse([trailing | reversed]))
  end

  defp replace_parts(binary, [{offset, length} | hits], from_replacement, from, reversed)
       when is_integer(offset) and is_integer(length) do
    between = part(binary, from, offset - from)
    replaced = from_replacement.(part(binary, offset, length))
    replace_parts(binary, hits, from_replacement, offset + length, [replaced, between | reversed])
  end

  defp alternatives(pattern) when is_binary(pattern) and byte_size(pattern) > 0, do: [pattern]

  defp alternatives({:bm, reference}), do: :exnative_bif.binary_pattern_needles(:bm, reference)
  defp alternatives({:ac, reference}), do: :exnative_bif.binary_pattern_needles(:ac, reference)

  defp alternatives([_ | _] = patterns) do
    ensure_patterns(patterns)
    patterns
  end

  defp alternatives(_), do: :erlang.error(:badarg)

  defp ensure_patterns([]), do: :ok

  defp ensure_patterns([binary | rest]) when is_binary(binary) and byte_size(binary) > 0,
    do: ensure_patterns(rest)

  defp ensure_patterns(_), do: :erlang.error(:badarg)

  defp bounds(options, size, selection) when is_list(options),
    do: scope_options(options, size, selection)

  defp bounds(_, _, _), do: :erlang.error(:badarg)

  defp scope_options([{:scope, {offset, length}} | rest], size, _current),
    do: scope_options(rest, size, window(size, offset, length))

  defp scope_options([_ | _], _, _), do: :erlang.error(:badarg)
  defp scope_options(_tail, _size, selection), do: selection

  defp window(size, offset, length)
       when is_integer(offset) and offset >= 0 and offset <= size and is_integer(length) do
    ending = offset + length

    case ending < 0 or ending > size do
      true -> :erlang.error(:badarg)
      false when length < 0 -> {ending, offset}
      false -> {offset, ending}
    end
  end

  defp window(_, _, _), do: :erlang.error(:badarg)

  defp split_options([{:scope, {offset, length}} | rest], size, {_, global, trim}),
    do: split_options(rest, size, {window(size, offset, length), global, trim})

  defp split_options([:global | rest], size, {scope, _, trim}),
    do: split_options(rest, size, {scope, true, trim})

  defp split_options([:trim | rest], size, {scope, global, :keep}),
    do: split_options(rest, size, {scope, global, :trailing})

  defp split_options([:trim | rest], size, state), do: split_options(rest, size, state)

  defp split_options([:trim_all | rest], size, {scope, global, _}),
    do: split_options(rest, size, {scope, global, :all})

  defp split_options([_ | _], _, _), do: :erlang.error(:badarg)
  defp split_options(_tail, _size, state), do: state

  defp halves(binary, ending, start) do
    [
      :erlang.binary_part(binary, 0, ending),
      :erlang.binary_part(binary, start, byte_size(binary) - start)
    ]
  end

  defp trimmed(parts, :keep), do: parts
  defp trimmed(parts, :all), do: for(part <- parts, part !== <<>>, do: part)
  defp trimmed(parts, :trailing), do: :lists.reverse(drop_empty(:lists.reverse(parts)))

  defp drop_empty([<<>> | rest]), do: drop_empty(rest)
  defp drop_empty(rest), do: rest

  defp first_match(_binary, _patterns, start, finish) when start >= finish, do: :nomatch

  defp first_match(binary, patterns, start, finish),
    do: :exnative_bif.binary_first_match(binary, patterns, start, finish)
end
