defmodule ExNative.Native.EnumSlide do
  @moduledoc false

  def slide(source, index, insertion) when is_integer(index),
    do: move(source, index, index, insertion)

  def slide(source, %Range{first: first, last: last, step: 1}, insertion),
    do: move(source, first, last, insertion)

  def slide(_source, %Range{} = indices, _insertion) do
    invalid(:erlang.iolist_to_binary(["Enum.slide/3 does not accept ranges with custom steps, got: ", inspect(indices)]))
  end

  defp move(source, first, last, target) do
    case normalize(source, first, last, target) do
      {:move, from, to, destination} -> move_normalized(source, from, to, destination)
      {:unchanged, _, _, _} -> Enum.to_list(source)
    end
  end

  @spec normalize(term(), integer(), integer(), integer()) :: {atom(), integer(), integer(), integer()}
  defp normalize(source, first, last, target)
       when :erlang.orelse(first < 0, :erlang.orelse(last < 0, target < 0)) do
    size = Enum.count(source)
    first = max(0, offset(first, size))
    target = offset(target, size)

    case :erlang.andalso(first < size, first != target) do
      true -> normalize(source, first, offset(last, size), target)
      false -> {:unchanged, first, last, target}
    end
  end

  defp normalize(_source, first, last, target), do: {:move, first, last, target}

  defp move_normalized(source, first, _last, first), do: Enum.to_list(source)

  defp move_normalized(_source, first, last, target) when :erlang.andalso(target > first, target <= last) do
    invalid(:erlang.iolist_to_binary([
      "insertion index for slide must be outside the range being moved (tried to insert ",
      Integer.to_string(first), "..", Integer.to_string(last), " at ", Integer.to_string(target), ")"
    ]))
  end

  defp move_normalized(source, first, last, _target) when first > last, do: Enum.to_list(source)

  defp move_normalized(source, first, last, target) when target < first,
    do: rotate(Enum.to_list(source), target, first, last + 1)

  defp move_normalized(source, first, last, target),
    do: rotate(Enum.to_list(source), first, last + 1, target + 1)

  defp rotate(items, first, middle, stop) do
    {prefix, rest} = Enum.split(items, first)
    {left, rest} = Enum.split(rest, middle - first)
    {right, tail} = Enum.split(rest, stop - middle)
    prefix ++ right ++ left ++ tail
  end

  defp offset(index, size) when index < 0, do: index + size
  defp offset(index, _size), do: index

  defp invalid(message), do: :erlang.error(ArgumentError.exception(message))
end
