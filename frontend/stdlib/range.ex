Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Range do
  @moduledoc false
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  def new(first, last) when is_integer(first) and is_integer(last) and first <= last,
    do: new(first, last, 1)

  def new(first, last) when is_integer(first) and is_integer(last) do
    IO.puts(:stderr,
      "warning: Range.new/2 and first..last default to a step of -1 when last < first. " <>
        "Use Range.new(first, last, -1) or first..last//-1, or pass 1 if that was your intention")
    new(first, last, -1)
  end

  def new(first, last, step)
      when is_integer(first) and is_integer(last) and is_integer(step) and step != 0,
    do: %Range{first: first, last: last, step: step}

  def new(first, last, step) do
    message = <<"ranges (first..last//step) expect both sides to be integers and the step to be a ",
      "non-zero integer, got: ", inspect(first)::binary, "..", inspect(last)::binary, "//", inspect(step)::binary>>
    :erlang.error(ArgumentError.exception(message))
  end

  def size(%{__struct__: Range, first: first, last: last, step: step}) do
    case empty?(first, last, step) do
      true -> 0
      false -> div(last - first, step) + 1
    end
  end

  def size(%{__struct__: Range, first: first, last: last}), do: abs(last - first) + 1

  def shift(%Range{} = range, 0), do: range
  def shift(%Range{first: first, last: last, step: step}, count) when is_integer(count) do
    displacement = count * step
    Range.new(first + displacement, last + displacement, step)
  end

  def split(%Range{first: first, last: last, step: step} = range, count) when is_integer(count) do
    case empty?(first, last, step) do
      true -> {Range.new(first, first - step, step), Range.new(last + step, last, step)}
      false ->
        index = split_index(count, range)
        middle = clip_split(first + (index - 1) * step, first - step, last, step)
        {Range.new(first, middle, step), Range.new(middle + step, last, step)}
    end
  end

  defp split_index(count, range) when count < 0, do: size(range) + count
  defp split_index(count, _), do: count

  defp clip_split(point, start, finish, step) when step < 0,
    do: min(start, max(finish, point))
  defp clip_split(point, start, finish, _), do: max(start, min(finish, point))

  def to_list(%{__struct__: Range, first: first, step: step} = range) do
    case size(range) do
      0 -> []
      count -> list_from_end(first + (count - 1) * step, first, step, [])
    end
  end

  def to_list(%{__struct__: Range, first: first, last: last}),
    do: list_from_end(last, first, direction(first, last), [])

  defp direction(first, last) when first <= last, do: 1
  defp direction(_, _), do: -1

  defp list_from_end(first, first, _step, list), do: [first | list]
  defp list_from_end(current, first, step, list),
    do: list_from_end(current - step, first, step, [current | list])

  def disjoint?(%Range{first: a, last: a_end, step: a_step},
                %Range{first: b, last: b_end, step: b_step}) do
    low = max(min(a, a_end), min(b, b_end))
    high = min(max(a, a_end), max(b, b_end))
    signed_singleton = negative_singleton?(a, a_end, a_step) or negative_singleton?(b, b_end, b_step)
    case {empty?(a, a_end, a_step), empty?(b, b_end, b_step), low > high, signed_singleton} do
      {false, false, false, false} -> incongruent?(a, abs(a_step), b, abs(b_step), low, high)
      # The pinned disjointness calculation retains the sign on a singleton.
      {false, false, false, true} -> abs(a_step) != 1 or abs(b_step) != 1
      _ -> true
    end
  end

  defp negative_singleton?(point, point, step), do: step < 0
  defp negative_singleton?(_, _, _), do: false

  # The Bézout coefficient locates an intersection modulo the least common
  # multiple. Shift it into the shared interval without visiting its members.
  defp incongruent?(first, a_step, second, b_step, low, high) do
    {gcd, coefficient, _} = Integer.extended_gcd(a_step, b_step)
    distance = second - first
    case rem(distance, gcd) do
      0 ->
        period = div(a_step, gcd) * b_step
        common = first + a_step * coefficient * div(distance, gcd)
        low + Integer.mod(common - low, period) > high
      _ -> true
    end
  end

  defp empty?(first, last, step) when step > 0, do: first > last
  defp empty?(first, last, _), do: first < last
end
