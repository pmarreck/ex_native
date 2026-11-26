defmodule NativeDeclaredSlice do
  defstruct [:mode, :items]
end

defimpl Enumerable, for: NativeDeclaredSlice do
  def slice(%NativeDeclaredSlice{mode: mode, items: items}) do
    IO.puts("slice")
    if mode == "slice-error", do: raise("slice failed")
    {:ok, 3, callback(items, mode)}
  end

  defp callback(items, mode) do
    IO.puts("callback prepared")

    fn start, length, step ->
      IO.puts("callback #{start} #{length} #{step}")
      if mode == "callback-error", do: raise("callback failed")

      for index <- start..(start + (length - 1) * step)//step do
        {:ok, item} = Enum.fetch(items, index)
        item
      end
    end
  end

  def reduce(%NativeDeclaredSlice{items: items}, state, reducer) do
    IO.puts("reduce")
    Enumerable.List.reduce(items, state, reducer)
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
end

defmodule NativeEmptySlice do
  defstruct []
end

defimpl Enumerable, for: NativeEmptySlice do
  def slice(_) do
    IO.puts("empty slice")
    {:ok, 0, callback()}
  end

  defp callback do
    IO.puts("empty callback prepared")
    &empty_result/3
  end

  defp empty_result(_start, _length, _step), do: raise("unexpected empty callback")
  def reduce(_, state, reducer), do: Enumerable.List.reduce([], state, reducer)
  def count(_), do: {:ok, 0}
  def member?(_, _), do: {:ok, false}
end

defmodule NativeListSliceCallback do
  defstruct [:mode, :items]
end

defimpl Enumerable, for: NativeListSliceCallback do
  def slice(%{mode: mode}) do
    IO.puts("list slice")
    if mode == "slice-error", do: raise("list slice failed")
    {:ok, 3, callback(mode)}
  end

  defp callback(mode) do
    IO.puts("list callback prepared")

    fn %NativeListSliceCallback{items: items} ->
      IO.puts("list callback")
      if mode == "callback-error", do: raise("list callback failed")
      items
    end
  end

  def reduce(%NativeListSliceCallback{items: items}, state, reducer) do
    IO.puts("list reduce")
    Enumerable.List.reduce(items, state, reducer)
  end

  def count(_), do: {:ok, 3}
  def member?(_, _), do: {:error, __MODULE__}
end

defmodule NativeEmptyListSlice do
  defstruct []
end

defimpl Enumerable, for: NativeEmptyListSlice do
  def slice(_) do
    IO.puts("empty list slice")
    {:ok, 0, callback()}
  end

  defp callback do
    IO.puts("empty list callback prepared")
    &empty_result/1
  end

  defp empty_result(_source), do: raise("unexpected empty list callback")
  def reduce(_, state, reducer), do: Enumerable.List.reduce([], state, reducer)
  def count(_), do: {:ok, 0}
  def member?(_, _), do: {:error, __MODULE__}
end

defmodule NativeEnumerableSlice do
  def main do
    [amount, mode, word] = System.argv()

    try do
      result =
        case amount do
          "empty" -> Enum.take(empty_source(), -2)
          "last" -> Enum.take(source(mode, word), -1)
          "two" -> Enum.take(source(mode, word), -2)
          "exact" -> Enum.take(source(mode, word), -3)
          "min" -> Enum.take(source(mode, word), -9_223_372_036_854_775_808)
          _ -> Enum.take(source(mode, word), -9)
        end

      IO.puts(inspect(result))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  def list_callback do
    [amount, mode, word | _] = System.argv()

    try do
      result =
        case amount do
          "empty" -> Enum.take(empty_list_source(), -2)
          "argv" -> Enum.take(%NativeListSliceCallback{mode: mode, items: System.argv()}, -1)
          "argv-tail" ->
            [_ | arguments] = System.argv()
            Enum.take(%NativeListSliceCallback{mode: mode, items: arguments}, -1)

          "last" -> Enum.take(list_source(mode, word), -1)
          "two" -> Enum.take(list_source(mode, word), -2)
          _ -> Enum.take(list_source(mode, word), -9)
        end

      IO.puts(inspect(result))
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
  end

  defp list_source(mode, word) do
    IO.puts("list argument")
    if mode == "argument-error", do: raise("list argument failed")
    items =
      case mode do
        "short" -> [word]
        "missing" -> []
        "argv-mixed" -> System.argv()
        _ -> ["first", "second", word]
      end

    %NativeListSliceCallback{mode: mode, items: items}
  end

  defp empty_list_source do
    IO.puts("list argument")
    %NativeEmptyListSlice{}
  end

  defp source(mode, word) do
    IO.puts("argument")
    if mode == "argument-error", do: raise("argument failed")
    %NativeDeclaredSlice{mode: mode, items: ["first", "second", word]}
  end

  defp empty_source do
    IO.puts("argument")
    %NativeEmptySlice{}
  end
end
