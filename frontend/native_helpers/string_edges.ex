Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.String do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false

  def pad_leading(text, count), do: pad_leading(text, count, [" "])

  def pad_leading(text, count, padding) when is_binary(padding),
    do: pad_leading(text, count, String.graphemes(padding))

  def pad_leading(text, count, [_ | _] = padding)
      when is_binary(text) and is_integer(count) and count >= 0,
    do: pad(text, count, padding, :leading)

  def pad_trailing(text, count), do: pad_trailing(text, count, [" "])

  def pad_trailing(text, count, padding) when is_binary(padding),
    do: pad_trailing(text, count, String.graphemes(padding))

  def pad_trailing(text, count, [_ | _] = padding)
      when is_binary(text) and is_integer(count) and count >= 0,
    do: pad(text, count, padding, :trailing)

  defp pad(text, count, padding, side) do
    case count - String.length(text) do
      missing when missing <= 0 ->
        text

      missing ->
        filler = padding_bytes(padding, missing)

        case side do
          :leading -> <<filler::binary, text::binary>>
          :trailing -> <<text::binary, filler::binary>>
        end
    end
  end

  defp padding_bytes(padding, count) do
    case take_padding(padding, count, 0, []) do
      {:prefix, reversed} ->
        flatten_padding(reversed)

      {:cycle, reversed, period, remaining} ->
        {:prefix, remainder} = take_padding(padding, rem(remaining, period), 0, [])
        full_cycles = :binary.copy(flatten_padding(reversed), 1 + div(remaining, period))
        suffix = flatten_padding(remainder)
        <<full_cycles::binary, suffix::binary>>
    end
  end

  defp take_padding(_, 0, _, reversed), do: {:prefix, reversed}
  defp take_padding([], remaining, period, reversed), do: {:cycle, reversed, period, remaining}

  defp take_padding([element | rest], remaining, period, reversed) when is_binary(element),
    do: take_padding(rest, remaining - 1, period + 1, [element | reversed])

  defp take_padding([element | _], _, _, _) do
    message = :erlang.iolist_to_binary(["expected a string padding element, got: ", inspect(element)])
    :erlang.error(ArgumentError.exception(message))
  end

  defp flatten_padding(reversed), do: :erlang.iolist_to_binary(:lists.reverse(reversed))

  def replace_leading(text, match, replacement)
      when is_binary(text) and is_binary(match) and is_binary(replacement) do
    remaining = String.trim_leading(text, match)
    replace_trimmed(text, remaining, match, replacement, :leading)
  end

  def replace_trailing(text, match, replacement)
      when is_binary(text) and is_binary(match) and is_binary(replacement) do
    remaining = String.trim_trailing(text, match)
    replace_trimmed(text, remaining, match, replacement, :trailing)
  end

  def replace_suffix(text, match, replacement)
      when is_binary(text) and is_binary(match) and is_binary(replacement) do
    case String.ends_with?(text, match) do
      true ->
        part = :erlang.binary_part(text, 0, byte_size(text) - byte_size(match))
        <<part::binary, replacement::binary>>

      false ->
        text
    end
  end

  defp replace_trimmed(text, remaining, match, replacement, side) do
    case byte_size(text) - byte_size(remaining) do
      0 ->
        text

      removed ->
        repeated = :binary.copy(replacement, div(removed, byte_size(match)))

        case side do
          :leading -> <<repeated::binary, remaining::binary>>
          :trailing -> <<remaining::binary, repeated::binary>>
        end
    end
  end
end
