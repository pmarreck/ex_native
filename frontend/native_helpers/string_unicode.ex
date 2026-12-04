Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.StringUnicode do
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  @moduledoc false

  def normalize(binary, form)
      when is_binary(binary) and
             (form === :nfc or form === :nfd or form === :nfkc or form === :nfkd) do
    case normalized(binary, form) do
      text when is_binary(text) -> text
      {:error, prefix, rest} -> finish(rest, form, [prefix])
    end
  end

  def equivalent?(first, second) when is_binary(first) and is_binary(second) do
    normalize(first, :nfd) == normalize(second, :nfd)
  end

  def bag_distance("", _), do: 0.0
  def bag_distance(_, ""), do: 0.0

  def bag_distance(first, second) when is_binary(first) and is_binary(second) do
    left = String.graphemes(first)
    right = String.graphemes(second)
    left_counts = Enum.reduce(left, %{}, fn grapheme, counts ->
      Map.update(counts, grapheme, 1, fn count -> count + 1 end)
    end)

    {_remaining, shared} = Enum.reduce(right, {left_counts, 0}, fn grapheme, {counts, total} ->
      case Map.get(counts, grapheme, 0) do
        0 -> {counts, total}
        count -> {Map.put(counts, grapheme, count - 1), total + 1}
      end
    end)

    maximum = max(length(left), length(right))
    1.0 - (maximum - shared) / maximum
  end

  def count(binary, pattern) do
    case pattern do
      [] ->
        0

      "" ->
        1 + String.length(binary)

      %Regex{} = regex ->
        length(Regex.scan(regex, binary, return: :index))

      needles ->
        length(:binary.matches(binary, needles))
    end
  end

  def slice(text, %Range{first: first, last: last, step: step} = range)
      when is_binary(text) and is_integer(first) and is_integer(last) and is_integer(step) do
    case step do
      value when value > 0 ->
        slice_bounds(text, first, last, value)

      -1 when first > last ->
        IO.puts(:stderr, [
          "warning: negative steps are not supported in String.slice/2, pass ",
          Integer.to_string(first), "..", Integer.to_string(last), "//1 instead"
        ])
        slice_bounds(text, first, last, 1)

      _ ->
        message = :erlang.iolist_to_binary([
          "String.slice/2 does not accept ranges with negative steps, got: ",
          inspect(range)
        ])
        :erlang.error(%ArgumentError{message: message})
    end
  end

  def slice(text, %{__struct__: Range, first: first, last: last})
      when is_binary(text) and is_integer(first) and is_integer(last) do
    case first <= last do
      true -> slice_bounds(text, first, last, 1)
      false -> slice(text, %Range{first: first, last: last, step: -1})
    end
  end

  defp slice_bounds(text, first, last, step) when first >= 0 and last >= 0,
    do: slice_window(text, first, last, step)

  defp slice_bounds(text, first, -1, step) when first >= 0 do
    {_, remainder} = String.split_at(text, first)
    take_stride(remainder, step)
  end

  defp slice_bounds(text, first, last, step) do
    size = String.length(text)
    from = max(0, normalize_index(first, size))
    to = normalize_index(last, size)
    slice_window(text, from, to, step)
  end

  defp normalize_index(index, size) when index < 0, do: size + index
  defp normalize_index(index, _size), do: index

  defp slice_window(_text, from, to, _step) when to < from, do: ""

  defp slice_window(text, from, to, step) do
    selected = String.slice(text, from, to - from + 1)
    take_stride(selected, step)
  end

  defp take_stride(text, 1), do: text
  defp take_stride(text, step), do: accumulate_stride(text, step - 1, [])

  @spec accumulate_stride(binary(), integer(), [binary()]) :: binary()
  defp accumulate_stride(text, skip, selected) do
    case String.next_grapheme(text) do
      nil ->
        :erlang.iolist_to_binary(:lists.reverse(selected))

      {grapheme, rest} ->
        {_, remaining} = String.split_at(rest, skip)
        accumulate_stride(remaining, skip, [grapheme | selected])
    end
  end

  # A malformed byte separates normalization runs and remains in the final
  # binary. Keep the chunks in reverse order and join them once.
  @spec finish(binary(), atom(), [binary()]) :: binary()
  defp finish(<<byte, rest::binary>>, form, chunks) do
    case normalized(rest, form) do
      text when is_binary(text) ->
        IO.iodata_to_binary(:lists.reverse([text, <<byte>> | chunks]))

      {:error, prefix, remaining} ->
        finish(remaining, form, [prefix, <<byte>> | chunks])
    end
  end

  defp normalized(binary, :nfc), do: :unicode.characters_to_nfc_binary(binary)
  defp normalized(binary, :nfd), do: :unicode.characters_to_nfd_binary(binary)
  defp normalized(binary, :nfkc), do: :unicode.characters_to_nfkc_binary(binary)
  defp normalized(binary, :nfkd), do: :unicode.characters_to_nfkd_binary(binary)
end
