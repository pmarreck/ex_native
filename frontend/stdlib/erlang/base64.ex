Code.require_file("../../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Base64 do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :argument_error, 1}}

  def encode(data), do: encode(data, %{})
  def encode(data, options), do: bytes_to_binary(encode_to_string(data, options))
  def encode_to_string(data), do: encode_to_string(data, %{})

  def encode_to_string(data, options) do
    {mode, padding} = options(options)
    encode_bytes(byte_list(data), mode, padding, [])
  end

  def decode(data), do: decode(data, %{})
  def decode(data, options), do: bytes_to_binary(decode_to_string(data, options))
  def decode_to_string(data), do: decode_to_string(data, %{})

  def decode_to_string(data, options) do
    {mode, padding} = options(options)
    decode_quanta(ordinary_tokens(byte_list(data), mode, []), padding, [])
  end

  def mime_decode(data), do: mime_decode(data, %{})
  def mime_decode(data, options), do: bytes_to_binary(mime_decode_to_string(data, options))
  def mime_decode_to_string(data), do: mime_decode_to_string(data, %{})

  def mime_decode_to_string(data, options) do
    {mode, padding} = options(options)
    {tokens, had_padding} = mime_tokens(byte_list(data), mode, false, [])
    effective_padding = padding and not had_padding
    decode_quanta(tokens, effective_padding, [])
  end

  defp options(options) when is_map(options) do
    mode = case options do
      %{mode: :urlsafe} -> :urlsafe
      _ -> :standard
    end
    padding = case options do
      %{padding: false} -> false
      _ -> true
    end
    {mode, padding}
  end

  defp byte_list(data) when is_binary(data), do: binary_bytes(data, [])
  defp byte_list(data) when is_list(data), do: data

  defp binary_bytes(<<>>, acc), do: :lists.reverse(acc)
  defp binary_bytes(<<byte, rest::binary>>, acc), do: binary_bytes(rest, [byte | acc])

  defp bytes_to_binary(bytes), do: byte_chunks(bytes, [])
  defp byte_chunks([], []), do: <<>>
  defp byte_chunks([], reversed), do: :erlang.iolist_to_binary(:lists.reverse(reversed, []))
  defp byte_chunks([byte | rest], reversed) when is_integer(byte),
    do: byte_chunks(rest, [<<byte>> | reversed])

  defp encode_bytes([], _mode, _padding, acc), do: :lists.reverse(acc)
  defp encode_bytes([a], mode, padding, acc)
      when is_integer(a) and a >= 0 and a <= 255 do
    first = encoded(div(a, 4), mode)
    second = encoded(rem(a, 4) * 16, mode)
    finish_encode([second, first | acc], padding, 2)
  end
  defp encode_bytes([a, b], mode, padding, acc)
      when is_integer(a) and a >= 0 and a <= 255 and is_integer(b) and b >= 0 and b <= 255 do
    first = encoded(div(a, 4), mode)
    second = encoded(rem(a, 4) * 16 + div(b, 16), mode)
    third = encoded(rem(b, 16) * 4, mode)
    finish_encode([third, second, first | acc], padding, 1)
  end
  defp encode_bytes([a, b, c | rest], mode, padding, acc)
      when is_integer(a) and a >= 0 and a <= 255 and is_integer(b) and b >= 0 and b <= 255
      and is_integer(c) and c >= 0 and c <= 255 do
    first = encoded(div(a, 4), mode)
    second = encoded(rem(a, 4) * 16 + div(b, 16), mode)
    third = encoded(rem(b, 16) * 4 + div(c, 64), mode)
    fourth = encoded(rem(c, 64), mode)
    encode_bytes(rest, mode, padding, [fourth, third, second, first | acc])
  end
  defp encode_bytes([_ | _], _mode, _padding, _acc), do: badarg()

  defp finish_encode(reversed, false, _count), do: :lists.reverse(reversed)
  defp finish_encode(reversed, true, 1), do: :lists.reverse([?= | reversed])
  defp finish_encode(reversed, true, 2), do: :lists.reverse([?=, ?= | reversed])

  defp encoded(value, _mode) when value < 26, do: ?A + value
  defp encoded(value, _mode) when value < 52, do: ?a + value - 26
  defp encoded(value, _mode) when value < 62, do: ?0 + value - 52
  defp encoded(62, :standard), do: ?+
  defp encoded(63, :standard), do: ?/
  defp encoded(62, :urlsafe), do: ?-
  defp encoded(63, :urlsafe), do: ?_

  defp ordinary_tokens([], _mode, acc), do: :lists.reverse(acc)
  defp ordinary_tokens([byte | rest], mode, acc) do
    case digit(byte, mode) do
      :space -> ordinary_tokens(rest, mode, acc)
      value -> ordinary_tokens(rest, mode, [value | acc])
    end
  end

  defp mime_tokens([], _mode, padding, acc), do: {:lists.reverse(acc), padding}
  defp mime_tokens([byte | rest], mode, padding, acc) do
    case digit(byte, mode) do
      :eq -> mime_tokens(rest, mode, true, acc)
      value when is_integer(value) -> mime_tokens(rest, mode, false, [value | acc])
      _junk -> mime_tokens(rest, mode, padding, acc)
    end
  end

  defp digit(byte, _mode) when byte >= ?A and byte <= ?Z, do: byte - ?A
  defp digit(byte, _mode) when byte >= ?a and byte <= ?z, do: byte - ?a + 26
  defp digit(byte, _mode) when byte >= ?0 and byte <= ?9, do: byte - ?0 + 52
  defp digit(?+, :standard), do: 62
  defp digit(?/, :standard), do: 63
  defp digit(?-, :urlsafe), do: 62
  defp digit(?_, :urlsafe), do: 63
  defp digit(?=, _mode), do: :eq
  defp digit(?\t, _mode), do: :space
  defp digit(?\n, _mode), do: :space
  defp digit(?\r, _mode), do: :space
  defp digit(?\s, _mode), do: :space
  defp digit(_byte, _mode), do: :bad

  defp decode_quanta([], _padding, acc), do: :lists.reverse(acc)
  defp decode_quanta([a, b, c, d | rest], padding, acc)
      when is_integer(a) and is_integer(b) and is_integer(c) and is_integer(d) do
    first = first_byte(a, b)
    second = second_byte(b, c)
    third = rem(c, 4) * 64 + d
    decode_quanta(rest, padding, [third, second, first | acc])
  end
  defp decode_quanta([a, b, :eq, :eq | rest], _padding, acc),
    do: finish_one(a, b, rest, acc)
  defp decode_quanta([a, b, c, :eq | rest], _padding, acc),
    do: finish_two(a, b, c, rest, acc)
  defp decode_quanta([a, b, :eq], false, acc), do: finish_one(a, b, [], acc)
  defp decode_quanta([a, b, c], false, acc), do: finish_two(a, b, c, [], acc)
  defp decode_quanta([a, b], false, acc), do: finish_one(a, b, [], acc)
  defp decode_quanta([_, _, _], true, _acc), do: :erlang.error(:missing_padding)
  defp decode_quanta([_, _], true, _acc), do: :erlang.error(:missing_padding)
  defp decode_quanta([_, _, _, _ | _], _padding, _acc), do: badarg()

  defp finish_one(a, b, rest, acc) when is_integer(a) and is_integer(b),
    do: finish_padding(rest, [first_byte(a, b) | acc])
  defp finish_one(_a, b, _rest, _acc) when is_atom(b), do: :erlang.error(:badarith)
  defp finish_one(_a, _b, _rest, _acc), do: badarg()

  defp finish_two(a, b, c, rest, acc)
      when is_integer(a) and is_integer(b) and is_integer(c),
    do: finish_padding(rest, [second_byte(b, c), first_byte(a, b) | acc])
  defp finish_two(_a, _b, c, _rest, _acc) when is_atom(c), do: :erlang.error(:badarith)
  defp finish_two(_a, _b, _c, _rest, _acc), do: badarg()

  defp first_byte(a, b), do: a * 4 + div(b, 16)
  defp second_byte(b, c), do: rem(b, 16) * 16 + div(c, 4)

  defp finish_padding([], acc), do: :lists.reverse(acc)
  defp finish_padding([next | _], acc) do
    case next do
      :end_of_input -> :lists.reverse(acc)
    end
  end

  defp badarg, do: :exnative_bif.argument_error("")
end
