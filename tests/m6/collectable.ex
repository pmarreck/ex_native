defmodule NativeCollectBuffer do
  defstruct seed: "initial"
end

defimpl Collectable, for: NativeCollectBuffer do
  def into(%NativeCollectBuffer{seed: initial}) do
    IO.puts("into")

    {initial,
     fn
       _state, {:cont, item} ->
         IO.puts(item)
         item

       state, :done ->
         IO.puts("done")
         if state === "done-error", do: raise("done failed"), else: %NativeCollectBuffer{seed: state}

       state, :halt ->
         IO.puts("halt")
         IO.puts(initial)
         IO.puts(state)
         if state === "halt-error", do: raise("halt failed"), else: :ok
     end}
  end
end

defmodule NativeEnumerableBuffer do
  defstruct values: []
end

defimpl Enumerable, for: NativeEnumerableBuffer do
  def reduce(%NativeEnumerableBuffer{values: items}, accumulator, reducer) do
    IO.puts("reduce")
    Enumerable.List.reduce(observed(items), accumulator, reducer)
  end

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}

  defp observed(items) do
    IO.puts("items")
    items
  end
end

defmodule NativeEnumerableRange do
  defstruct [:range]
end

defimpl Enumerable, for: NativeEnumerableRange do
  def reduce(%NativeEnumerableRange{range: range}, accumulator, reducer) do
    IO.puts("range")
    Enumerable.Range.reduce(range, accumulator, reducer)
  end

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}
end

defmodule NativePostEffectSource do
  defstruct values: ["value"]
end

defimpl Enumerable, for: NativePostEffectSource do
  def reduce(%NativePostEffectSource{values: items}, accumulator, reducer) do
    result = Enumerable.List.reduce(items, accumulator, reducer)
    IO.puts("after reduce")
    result
  end

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}
end

defmodule NativeCustomCollection do
  def main do
    mode = List.first(System.argv(), "ok")

    result =
      for word <- words(mode), into: seed(mode), uniq: true do
        IO.puts("yield")

        if (mode === "body-error" or mode === "halt-error") and word === "b" do
          raise "body failed"
        else
          word
        end
      end

    %NativeCollectBuffer{seed: value} = result
    IO.puts(value)
  end

  def empty do
    result = for value <- [], into: seed("ok"), do: value
    %NativeCollectBuffer{seed: value} = result
    IO.puts(value)
  end

  def enumerable do
    filtered =
      for word <- wrapped(["x", "skip", "y"]), word !== "skip" do
        IO.puts(word)
        word
      end

    IO.puts(length(filtered))
    %NativeCollectBuffer{seed: collected} = for item <- wrapped(["c"]), into: seed("ok"), do: item
    IO.puts(collected)

    empty = for value <- wrapped([]), do: value
    IO.puts(length(empty))
    bounds = 1..3
    range = for value <- %NativeEnumerableRange{range: bounds}, value > 1, do: value
    IO.puts(length(range))
    IO.puts(List.first(range, 0))

    reduced = for item <- wrapped(["r", "s"]), reduce: reduce_seed() do
      _accumulator -> item
    end
    IO.puts(reduced)
  end

  def post_effect do
    for item <- %NativePostEffectSource{}, do: IO.puts(item)
  end

  defp wrapped(items) do
    IO.puts("wrapper")
    %NativeEnumerableBuffer{values: items}
  end

  defp seed(mode) do
    IO.puts("seed")
    %NativeCollectBuffer{seed: if(mode === "halt-error", do: mode, else: "initial")}
  end

  defp reduce_seed do
    IO.puts("reduce seed")
    "initial"
  end

  defp words(mode) do
    IO.puts("source")
    if mode === "done-error", do: ["done-error"], else: ["a", "b", "a"]
  end
end
