defmodule ExNative.Native.StreamZipGroup do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def zip_with(sources, mapper) when is_function(mapper, 1) do
    fn command, reducer ->
      {_status, cursors} = Enumerable.reduce(sources, {:cont, []}, fn source, reversed ->
        {:cont, [open(source) | reversed]}
      end)
      reduce_rows(Enum.reverse(cursors), command, mapper, reducer)
    end
  end

  def enum_zip_with(sources, mapper) do
    reversed = enum_zip_reduce(sources, [], fn row, result -> [mapper.(row) | result] end)
    Enum.reverse(reversed)
  end

  def enum_zip_reduce(sources, initial, accumulate) when is_function(accumulate, 2) do
    stream = zip_with(sources, fn row -> row end)
    {_status, acc} = Enumerable.reduce(stream, {:cont, initial}, fn row, acc ->
      {:cont, accumulate.(row, acc)}
    end)
    acc
  end

  defp open(source) do
    cursor = fn command -> Enumerable.reduce(source, command, &yield_one/2) end
    {:open, cursor}
  end

  defp yield_one(item, _acc), do: {:suspend, {:value, item}}

  defp reduce_rows(cursors, {:halt, acc}, _mapper, _reducer) do
    close(cursors)
    {:halted, acc}
  end

  defp reduce_rows(cursors, {:suspend, acc}, mapper, reducer) do
    {:suspended, acc, fn command -> reduce_rows(cursors, command, mapper, reducer) end}
  end

  defp reduce_rows([], {:cont, acc}, _mapper, _reducer), do: {:done, acc}

  defp reduce_rows(cursors, {:cont, acc}, mapper, reducer) do
    step = :exnative_bif.on_error(
      fn ->
        case read_row(cursors, [], []) do
          {:row, values, next} -> {:continue, next, reducer.(mapper.(values), acc)}
          {:end, remaining} -> close(remaining); :stop
        end
      end,
      fn -> close(cursors) end
    )

    case step do
      {:continue, next, command} -> reduce_rows(next, command, mapper, reducer)
      :stop -> {:done, acc}
    end
  end

  defp read_row([], values, updated),
    do: {:row, Enum.reverse(values), Enum.reverse(updated)}

  defp read_row([{:finished, _cursor} | rest], _values, updated),
    do: {:end, Enum.reverse(updated) ++ rest}

  defp read_row([{:open, cursor} | rest], values, updated) do
    case cursor.({:cont, nil}) do
      {:suspended, {:value, item}, continuation} ->
        read_row(rest, [item | values], [{:open, continuation} | updated])

      {_status, {:value, item}} ->
        read_row(rest, [item | values], [{:finished, cursor} | updated])

      {_status, nil} ->
        {:end, Enum.reverse(updated) ++ rest}
    end
  end

  defp close([]), do: :ok
  defp close([{_state, cursor} | rest]) do
    cursor.({:halt, nil})
    close(rest)
  end
end
