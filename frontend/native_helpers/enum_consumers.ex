Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.EnumConsumers do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  def all?(enumerable), do: all?(enumerable, fn item -> item end)

  def all?(enumerable, predicate) do
    reduce_while(enumerable, true, fn item, _previous ->
      case predicate.(item) do
        false -> {:halt, false}
        nil -> {:halt, false}
        _ -> {:cont, true}
      end
    end)
  end

  def any?(enumerable), do: any?(enumerable, fn item -> item end)

  def any?(enumerable, predicate) do
    reduce_while(enumerable, false, fn item, _previous ->
      case predicate.(item) do
        false -> {:cont, false}
        nil -> {:cont, false}
        _ -> {:halt, true}
      end
    end)
  end

  def count(enumerable) do
    case Enumerable.count(enumerable) do
      {:ok, size} when is_integer(size) -> size
      {:error, _implementation} -> reduce_while(enumerable, 0, fn _item, size -> {:cont, size + 1} end)
    end
  end

  def count(enumerable, predicate) do
    reduce_while(enumerable, 0, fn item, size ->
      case predicate.(item) do
        false -> {:cont, size}
        nil -> {:cont, size}
        _ -> {:cont, size + 1}
      end
    end)
  end

  def count_until(enumerable, limit) when is_integer(limit) and limit > 0 do
    case Enumerable.count(enumerable) do
      {:ok, size} when size > limit -> limit
      {:ok, size} -> size
      {:error, _implementation} ->
        reduce_while(enumerable, 0, fn _item, size -> stop_at_limit(size + 1, limit) end)
    end
  end

  def count_until(_enumerable, limit) when is_integer(limit), do: bad_limit(limit)

  def count_until(enumerable, predicate, limit)
      when is_integer(limit) and limit > 0 and is_function(predicate, 1) do
    reduce_while(enumerable, 0, fn item, size ->
      case predicate.(item) do
        false -> {:cont, size}
        nil -> {:cont, size}
        _ -> stop_at_limit(size + 1, limit)
      end
    end)
  end

  def count_until(_enumerable, predicate, limit) when is_integer(limit) and is_function(predicate, 1),
    do: bad_limit(limit)

  defp stop_at_limit(size, size), do: {:halt, size}
  defp stop_at_limit(size, _limit), do: {:cont, size}

  defp bad_limit(limit) do
    message = :erlang.iolist_to_binary(["expected limit to be greater than 0, got: ", Integer.to_string(limit)])
    :erlang.error(ArgumentError.exception(message))
  end

  def empty?([]), do: true
  def empty?([_ | _]), do: false

  def empty?(enumerable) do
    case Enumerable.count(enumerable) do
      {:ok, size} -> size == 0
      {:error, _implementation} -> reduce_while(enumerable, true, fn _item, _previous -> {:halt, false} end)
    end
  end

  # The operator evaluates the value first.
  def __in__(sought, enumerable), do: member?(enumerable, sought)

  def member?(enumerable, sought) do
    case Enumerable.member?(enumerable, sought) do
      {:ok, answer} -> answer
      {:error, _implementation} ->
        reduce_while(enumerable, false, fn item, _previous ->
          case item === sought do
            true -> {:halt, true}
            false -> {:cont, false}
          end
        end)
    end
  end

  def find(enumerable, predicate), do: find(enumerable, nil, predicate)

  def find(enumerable, default, predicate) do
    reduce_while(enumerable, default, fn item, previous ->
      case predicate.(item) do
        false -> {:cont, previous}
        nil -> {:cont, previous}
        _ -> {:halt, item}
      end
    end)
  end

  def find_value(enumerable, mapper), do: find_value(enumerable, nil, mapper)

  def find_value(enumerable, default, mapper) do
    reduce_while(enumerable, default, fn item, previous ->
      case mapper.(item) do
        false -> {:cont, previous}
        nil -> {:cont, previous}
        value -> {:halt, value}
      end
    end)
  end

  def product(enumerable), do: product_by(enumerable, fn item -> item end)

  def product_by(enumerable, mapper) do
    reduce_while(enumerable, 1, fn item, product -> {:cont, multiply(product, mapper.(item))} end)
  end

  defp multiply(a, b) when is_float(a) and is_float(b), do: a * b
  defp multiply(a, b) when is_float(a) and is_integer(b), do: a * b
  defp multiply(a, b) when is_integer(a) and is_float(b), do: a * b
  defp multiply(a, b) when is_integer(a) and is_integer(b), do: a * b

  def sum_by(enumerable, mapper) do
    reduce_while(enumerable, 0, fn item, sum -> {:cont, sum + mapper.(item)} end)
  end

  def reject(enumerable, predicate) do
    reversed = reduce_while(enumerable, [], fn item, reversed ->
      case predicate.(item) do
        false -> {:cont, [item | reversed]}
        nil -> {:cont, [item | reversed]}
        _ -> {:cont, reversed}
      end
    end)

    Enum.reverse(reversed)
  end

  def take_while(enumerable, predicate) do
    reversed = reduce_while(enumerable, [], fn item, reversed ->
      case predicate.(item) do
        false -> {:halt, reversed}
        nil -> {:halt, reversed}
        _ -> {:cont, [item | reversed]}
      end
    end)

    Enum.reverse(reversed)
  end

  def drop_while(enumerable, predicate) do
    {_dropping, reversed} = reduce_while(enumerable, {true, []}, fn
      item, {false, reversed} ->
        {:cont, {false, [item | reversed]}}

      item, {true, reversed} ->
        case predicate.(item) do
          false -> {:cont, {false, [item | reversed]}}
          nil -> {:cont, {false, [item | reversed]}}
          _ -> {:cont, {true, reversed}}
        end
    end)

    Enum.reverse(reversed)
  end

  def reduce_while(enumerable, initial, reducer) do
    case Enumerable.reduce(enumerable, {:cont, initial}, reducer) do
      {:done, result} -> result
      {:halted, result} -> result
    end
  end
end
