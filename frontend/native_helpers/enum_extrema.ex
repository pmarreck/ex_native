defmodule ExNative.Native.EnumExtrema do
  import Kernel, except: [max: 2, min: 2]

  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def max(source), do: max_or(source, &missing/0)
  def max_or(source, empty), do: max(source, &greater_or_equal/2, empty)
  def max(source, sorter), do: max(source, sorter, &missing/0)
  def max(source, sorter, empty), do: pick(source, sorter, empty)

  def min(source), do: min_or(source, &missing/0)
  def min_or(source, empty), do: min(source, &less_or_equal/2, empty)
  def min(source, sorter), do: min(source, sorter, &missing/0)
  def min(source, sorter, empty), do: pick(source, sorter, empty)

  def max_by(source, key), do: max_by_or(source, key, &missing/0)
  def max_by_or(source, key, empty), do: max_by(source, key, &greater_or_equal/2, empty)
  def max_by(source, key, sorter), do: max_by(source, key, sorter, &missing/0)
  def max_by(source, key, sorter, empty), do: pick_by(source, key, sorter, empty)

  def min_by(source, key), do: min_by_or(source, key, &missing/0)
  def min_by_or(source, key, empty), do: min_by(source, key, &less_or_equal/2, empty)
  def min_by(source, key, sorter), do: min_by(source, key, sorter, &missing/0)
  def min_by(source, key, sorter, empty), do: pick_by(source, key, sorter, empty)

  def min_max(source), do: min_max_or(source, &missing/0)
  def min_max_or(%Range{} = source, empty) do
    case endpoints(source) do
      :empty -> empty.()
      {:ends, first, last} -> {:erlang.min(first, last), :erlang.max(first, last)}
    end
  end
  def min_max_or(source, empty), do: min_max(source, &less/2, empty)
  def min_max(source, sorter), do: min_max(source, sorter, &missing/0)
  def min_max(source, sorter, empty), do: min_max_by(source, &identity/1, sorter, empty)

  def min_max_by(source, key), do: min_max_by_or(source, key, &missing/0)
  def min_max_by_or(source, key, empty), do: min_max_by(source, key, &less/2, empty)
  def min_max_by(source, key, sorter), do: min_max_by(source, key, sorter, &missing/0)
  def min_max_by(source, key, sorter, empty), do: choose_pair(source, key, sorter, empty)

  defp identity(value), do: value
  defp greater_or_equal(first, second), do: first >= second
  defp less_or_equal(first, second), do: first <= second
  defp less(first, second), do: first < second
  defp missing, do: :exnative_bif.empty_enumeration()

  def maximum_order(compare), do: fn a, b -> compare.(a, b) != :lt end
  def minimum_order(compare), do: fn a, b -> compare.(a, b) != :gt end
  def pair_order(compare), do: fn a, b -> compare.(a, b) == :lt end

  defp endpoints(%Range{first: first, last: last, step: step})
       when :erlang.orelse(:erlang.andalso(step > 0, first <= last), :erlang.andalso(step < 0, first >= last)),
       do: {:ends, first, last - rem(last - first, step)}
  defp endpoints(%Range{}), do: :empty

  defp pick(%Range{} = range, sorter, empty) do
    case endpoints(range) do
      :empty -> empty.()
      {:ends, first, last} ->
        case sorter.(first, last) do
          true -> first
          false -> last
        end
    end
  end

  defp pick(source, sorter, empty), do: pick_by(source, &identity/1, sorter, empty)

  defp pick_by(source, key, sorter, empty) do
    {_status, selected} = Enumerable.reduce(source, {:cont, :empty}, fn
      candidate, :empty -> {:cont, {:picked, candidate, key.(candidate)}}
      candidate, {:picked, _, previous_key} = previous ->
        candidate_key = key.(candidate)
        case sorter.(previous_key, candidate_key) do
          true -> {:cont, previous}
          false -> {:cont, {:picked, candidate, candidate_key}}
        end
    end)

    case selected do
      :empty -> empty.()
      {:picked, value, _key} -> value
    end
  end

  defp choose_pair(source, key, sorter, empty) do
    {_status, selected} = Enumerable.reduce(source, {:cont, :empty}, fn
      candidate, :empty ->
        value = key.(candidate)
        {:cont, {:bounds, candidate, value, candidate, value}}

      candidate, {:bounds, low, low_key, high, high_key} = previous ->
        value = key.(candidate)
        case sorter.(value, low_key) do
          true -> {:cont, {:bounds, candidate, value, high, high_key}}
          false ->
            case sorter.(high_key, value) do
              true -> {:cont, {:bounds, low, low_key, candidate, value}}
              false -> {:cont, previous}
            end
        end
    end)

    case selected do
      :empty -> empty.()
      {:bounds, low, _, high, _} -> {low, high}
    end
  end
end
