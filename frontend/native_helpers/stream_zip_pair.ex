defmodule ExNative.Native.StreamZipPair do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def zip(left, right), do: zip_with(left, right, fn left, right -> {left, right} end)

  def zip_with(left, right, mapper) when is_function(mapper, 2) do
    fn command, reducer ->
      reduce_pair(pull(left), pull(right), command, mapper, reducer)
    end
  end

  def enum_zip(left, right), do: gather(zip(left, right))
  def enum_zip_with(left, right, mapper), do: gather(zip_with(left, right, mapper))

  def enum_zip_reduce(left, right, initial, reducer) when is_function(reducer, 3) do
    {_status, result} = Enumerable.reduce(zip(left, right), {:cont, initial}, fn {first, second}, acc ->
      {:cont, reducer.(first, second, acc)}
    end)
    result
  end

  defp gather(source) do
    {_status, items} = Enumerable.reduce(source, {:cont, []}, fn item, items ->
      {:cont, [item | items]}
    end)
    :lists.reverse(items)
  end

  defp pull(source), do: fn command -> Enumerable.reduce(source, command, &yield_one/2) end
  defp yield_one(item, _), do: {:suspend, {:item, item}}

  defp reduce_pair(left, right, {:suspend, acc}, mapper, reducer) do
    {:suspended, acc, fn command -> reduce_pair(left, right, command, mapper, reducer) end}
  end

  defp reduce_pair(left, right, {:halt, acc}, _mapper, _reducer) do
    close_both(left, right)
    {:halted, acc}
  end

  defp reduce_pair(left, right, {:cont, acc}, mapper, reducer) do
    left_value = :exnative_bif.on_error(fn -> left.({:cont, nil}) end, fn -> close(right) end)
    case left_value do
      {:suspended, {:item, first}, next_left} ->
        right_value = :exnative_bif.on_error(fn -> right.({:cont, nil}) end, fn -> close(next_left) end)
        case right_value do
          {:suspended, {:item, second}, next_right} ->
            command = :exnative_bif.on_error(
              fn -> reducer.(mapper.(first, second), acc) end,
              fn -> close_both(left, right) end
            )
            reduce_pair(next_left, next_right, command, mapper, reducer)
          {_status, _unused} ->
            close(next_left)
            {:done, acc}
        end
      {_status, _unused} ->
        close(right)
        {:done, acc}
    end
  end

  defp close_both(left, right) do
    :exnative_bif.on_error(fn -> close(left) end, fn -> close(right) end)
    close(right)
  end

  defp close(cursor), do: cursor.({:halt, nil})
end
