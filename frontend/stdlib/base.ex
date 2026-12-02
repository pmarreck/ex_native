defmodule ExNative.Std.Base do
  @moduledoc false
  import Bitwise, only: [band: 2, bor: 2, bsl: 2, bsr: 2]

  def encode16(data), do: encode16(data, [])
  def encode16(data, options) when is_binary(data), do: encode(data, :base16, options)
  def encode32(data), do: encode32(data, [])
  def encode32(data, options) when is_binary(data), do: encode(data, :base32, options)
  def hex_encode32(data), do: hex_encode32(data, [])
  def hex_encode32(data, options) when is_binary(data), do: encode(data, :hex32, options)
  def encode64(data), do: encode64(data, [])
  def encode64(data, options) when is_binary(data), do: encode(data, :base64, options)
  def url_encode64(data), do: url_encode64(data, [])
  def url_encode64(data, options) when is_binary(data), do: encode(data, :url64, options)

  def decode16(data), do: decode16(data, [])
  def decode16(data, options), do: maybe_decoded(decode(data, :base16, options, true))
  def decode32(data), do: decode32(data, [])
  def decode32(data, options), do: maybe_decoded(decode(data, :base32, options, true))
  def hex_decode32(data), do: hex_decode32(data, [])
  def hex_decode32(data, options), do: maybe_decoded(decode(data, :hex32, options, true))
  def decode64(data), do: decode64(data, [])
  def decode64(data, options) when is_binary(data), do: maybe_decoded(decode(data, :base64, options, true))
  def url_decode64(data), do: url_decode64(data, [])
  def url_decode64(data, options) when is_binary(data), do: maybe_decoded(decode(data, :url64, options, true))

  def decode16!(data), do: decode16!(data, [])
  def decode16!(data, options) when is_binary(data), do: decoded!(decode(data, :base16, options, true))
  def decode32!(data), do: decode32!(data, [])
  def decode32!(data, options) when is_binary(data), do: decoded!(decode(data, :base32, options, true))
  def hex_decode32!(data), do: hex_decode32!(data, [])
  def hex_decode32!(data, options) when is_binary(data), do: decoded!(decode(data, :hex32, options, true))
  def decode64!(data), do: decode64!(data, [])
  def decode64!(data, options) when is_binary(data), do: decoded!(decode(data, :base64, options, true))
  def url_decode64!(data), do: url_decode64!(data, [])
  def url_decode64!(data, options) when is_binary(data), do: decoded!(decode(data, :url64, options, true))

  def valid16?(data), do: valid16?(data, [])
  def valid16?(data, options) when is_binary(data), do: valid(decode(data, :base16, options, false))
  def valid32?(data), do: valid32?(data, [])
  def valid32?(data, options) when is_binary(data), do: valid(decode(data, :base32, options, false))
  def hex_valid32?(data), do: hex_valid32?(data, [])
  def hex_valid32?(data, options) when is_binary(data), do: valid(decode(data, :hex32, options, false))
  def valid64?(data), do: valid64?(data, [])
  def valid64?(data, options) when is_binary(data), do: valid(decode(data, :base64, options, false))
  def url_valid64?(data), do: url_valid64?(data, [])
  def url_valid64?(data, options) when is_binary(data), do: valid(decode(data, :url64, options, false))

  defp option([], _key, default), do: default
  defp option([{key, value} | _], key, _default), do: value
  defp option([_ | rest], key, default), do: option(rest, key, default)

  defp width(:base16), do: 4
  defp width(:base32), do: 5
  defp width(:hex32), do: 5
  defp width(:base64), do: 6
  defp width(:url64), do: 6

  defp block_size(4), do: 2
  defp block_size(5), do: 8
  defp block_size(6), do: 4

  defp decode_stride(6), do: 8
  defp decode_stride(width), do: block_size(width)

  defp alphabet(:base16, :upper), do: "0123456789ABCDEF"
  defp alphabet(:base16, :lower), do: "0123456789abcdef"
  defp alphabet(:base32, :upper), do: "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"
  defp alphabet(:base32, :lower), do: "abcdefghijklmnopqrstuvwxyz234567"
  defp alphabet(:hex32, :upper), do: "0123456789ABCDEFGHIJKLMNOPQRSTUV"
  defp alphabet(:hex32, :lower), do: "0123456789abcdefghijklmnopqrstuv"
  defp alphabet(:base64, _), do: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  defp alphabet(:url64, _), do: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"

  defp encode(data, format, options) do
    width = width(format)
    chars = encode_alphabet(width, format, options)
    result = encode_bits(data, chars, width, bsl(1, width) - 1, 0, 0, <<>>)
    case {width, option(options, :padding, true)} do
      {4, _} -> result
      {_, true} -> add_padding(result, rem(byte_size(result), block_size(width)), block_size(width))
      {_, false} -> result
    end
  end

  defp encode_alphabet(6, format, _), do: alphabet(format, :upper)
  defp encode_alphabet(_, format, options) do
    case option(options, :case, :upper) do
      :upper -> alphabet(format, :upper)
      :lower -> alphabet(format, :lower)
    end
  end

  # The accumulator keeps only the bits that have not contributed a digit.
  defp encode_bits(input, chars, width, mask, bits, count, output) when count >= width do
    rest = count - width
    digit = band(bsr(bits, rest), mask)
    encode_bits(input, chars, width, mask, band(bits, bsl(1, rest) - 1), rest,
      <<output::binary, char_at(chars, digit)>>)
  end

  defp encode_bits(<<byte, tail::binary>>, chars, width, mask, bits, count, output) do
    encode_bits(tail, chars, width, mask, bor(bsl(bits, 8), byte), count + 8, output)
  end

  defp encode_bits(<<>>, _chars, _width, _mask, _bits, 0, output), do: output
  defp encode_bits(<<>>, chars, width, _mask, bits, count, output),
    do: <<output::binary, char_at(chars, bsl(bits, width - count))>>

  defp char_at(data, index) do
    <<_::binary-size(^index), byte, _::binary>> = data
    byte
  end

  defp add_padding(output, 0, _), do: output
  defp add_padding(output, size, size), do: output
  defp add_padding(output, filled, size), do: add_padding(<<output::binary, ?=>>, filled + 1, size)

  defp decode(data, :base16, _options, _collect) when rem(byte_size(data), 2) != 0,
    do: {:length, byte_size(data)}

  defp decode(data, format, options, collect) when is_binary(data) do
    width = width(format)
    {chars, fold_case} = decode_alphabet(width, format, options)
    input = decode_input(width, data, options)
    padding = option(options, :padding, true)
    decode_blocks(input, {chars, fold_case, width, decode_stride(width)}, padding, collect, <<>>)
  end

  defp decode_alphabet(6, format, _), do: {alphabet(format, :upper), false}
  defp decode_alphabet(_, format, options) do
    case option(options, :case, :upper) do
      :upper -> {alphabet(format, :upper), false}
      :lower -> {alphabet(format, :lower), false}
      :mixed -> {alphabet(format, :upper), true}
    end
  end

  defp decode_input(6, input, options), do: ignore(input, option(options, :ignore, nil))
  defp decode_input(_, input, _), do: input

  defp ignore(input, nil), do: input
  defp ignore(input, :whitespace), do: strip_whitespace(input, <<>>)

  defp strip_whitespace(<<>>, output), do: output
  defp strip_whitespace(<<9, rest::binary>>, output), do: strip_whitespace(rest, output)
  defp strip_whitespace(<<10, rest::binary>>, output), do: strip_whitespace(rest, output)
  defp strip_whitespace(<<13, rest::binary>>, output), do: strip_whitespace(rest, output)
  defp strip_whitespace(<<32, rest::binary>>, output), do: strip_whitespace(rest, output)
  defp strip_whitespace(<<byte, rest::binary>>, output),
    do: strip_whitespace(rest, <<output::binary, byte>>)

  defp decode_blocks(<<>>, _codec, _padding, _collect, output), do: {:ok, output}

  defp decode_blocks(input, {_chars, _fold, _width, size} = codec, padding, collect, output)
       when byte_size(input) > size do
    <<block::binary-size(^size), rest::binary>> = input
    case read_digits(block, codec, collect, 0, 0, output) do
      {:ok, next} -> decode_blocks(rest, codec, padding, collect, next)
      error -> error
    end
  end

  defp decode_blocks(input, {_chars, _fold, width, size} = codec, padding, collect, output) do
    length = byte_size(input)
    case last_block(length, size, width, padding) do
      :padding -> :padding
      :partial -> read_digits(input, codec, collect, 0, 0, output)
      :full ->
        digits = trim_padding(input, width, length, 0)
        <<block::binary-size(^digits), _::binary>> = input
        read_digits(block, codec, collect, 0, 0, output)
    end
  end

  defp last_block(length, length, _, _), do: :full
  defp last_block(4, 8, 6, _), do: :full
  defp last_block(length, _, width, false) do
    case complete_digit_count?(length, width) do
      true -> :partial
      false -> :padding
    end
  end
  defp last_block(_, _, _, _), do: :padding

  defp complete_digit_count?(length, width) when length * width < 8, do: false
  defp complete_digit_count?(length, width), do: rem(length * width, 8) < width

  defp trim_padding(_input, 4, length, _pads), do: length
  defp trim_padding(input, width, length, pads) when pads < length do
    position = length - pads - 1
    case char_at(input, position) do
      ?= -> trim_padding(input, width, length, pads + 1)
      _ -> actual_digits(width, length, pads)
    end
  end
  defp trim_padding(_, width, length, pads), do: actual_digits(width, length, pads)

  defp actual_digits(width, length, pads) do
    case complete_digit_count?(length - pads, width) do
      true -> length - pads
      false -> length
    end
  end

  defp read_digits(<<>>, _codec, _collect, _bits, _count, output), do: {:ok, output}
  defp read_digits(<<byte, tail::binary>>, {chars, fold, width, _} = codec, collect, bits, count, output) do
    case digit_index(chars, folded(byte, fold), 0) do
      -1 -> {:character, byte}
      value -> take_decoded(tail, codec, collect, bor(bsl(bits, width), value), count + width, output)
    end
  end

  defp take_decoded(input, codec, collect, bits, count, output) when count >= 8 do
    rest = count - 8
    next = case collect do
      true -> <<output::binary, bsr(bits, rest)>>
      false -> output
    end
    read_digits(input, codec, collect, band(bits, bsl(1, rest) - 1), rest, next)
  end
  defp take_decoded(input, codec, collect, bits, count, output),
    do: read_digits(input, codec, collect, bits, count, output)

  defp folded(byte, true) when byte < ?a, do: byte
  defp folded(byte, true) when byte <= ?z, do: byte - (?a - ?A)
  defp folded(byte, _), do: byte

  defp digit_index(<<>>, _byte, _index), do: -1
  defp digit_index(<<byte, _::binary>>, byte, index), do: index
  defp digit_index(<<_, tail::binary>>, byte, index), do: digit_index(tail, byte, index + 1)

  defp maybe_decoded({:ok, _} = result), do: result
  defp maybe_decoded(_), do: :error

  defp valid({:ok, _}), do: true
  defp valid(_), do: false

  defp decoded!({:ok, output}), do: output
  defp decoded!(:padding), do: invalid("incorrect padding")
  defp decoded!({:length, length}) do
    size = Integer.to_string(length)
    invalid(<<"string given to decode has wrong length. An even number of bytes was expected, got: ",
      size::binary, ". Double check your string for unwanted characters or pad it accordingly">>)
  end
  defp decoded!({:character, byte}) do
    number = Integer.to_string(byte)
    character = inspect(<<byte>>, binaries: :as_strings)
    invalid(<<"non-alphabet character found: ", character::binary, " (byte ", number::binary, ")">>)
  end
  defp invalid(message), do: :erlang.error(ArgumentError.exception(message))
end
