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

defmodule NativeChangingCollector do
  defstruct [:mode]
end

defimpl Collectable, for: NativeChangingCollector do
  def into(%NativeChangingCollector{}) do
    {:initial,
     fn
       :initial, {:cont, word} -> IO.puts("first"); {:first, word}
       {:first, _}, {:cont, word} -> IO.puts("second"); word
       state, {:cont, word} when is_binary(state) -> IO.puts("next"); word
       :initial, :done -> :empty
       {:first, word}, :done -> word
       word, :done when is_binary(word) -> word
       :initial, :halt -> IO.puts("halt initial")
     end}
  end
end

defmodule NativeGrowingCollector do
  defstruct []
end

defimpl Collectable, for: NativeGrowingCollector do
  def into(%NativeGrowingCollector{}) do
    {:initial,
     fn
       accumulator, {:cont, word} -> {accumulator, word}
       accumulator, :done -> accumulator
       _accumulator, :halt -> :ok
     end}
  end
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

defmodule NativeGuardedSource do
  defstruct [:mode, :left, :right]
end

defimpl Enumerable, for: NativeGuardedSource do
  def reduce(%NativeGuardedSource{mode: mode, left: left}, state, reducer) when mode === "left" do
    IO.puts("guarded clause")
    Enumerable.List.reduce(left, state, reducer)
  end

  def reduce(%NativeGuardedSource{mode: mode, left: left, right: right}, state, reducer)
      when is_binary(mode) do
    IO.puts("choose source")

    case mode do
      "right" ->
        IO.puts("right branch")
        Enumerable.List.reduce(right, state, reducer)

      _ ->
        cond do
          mode === "again" ->
            IO.puts("conditional branch")
            Enumerable.List.reduce(right, state, reducer)

          true ->
            IO.puts("fallback branch")
            Enumerable.List.reduce(left, state, reducer)
        end
    end
  end

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}
end

defmodule NativePostEffectSource do
  defstruct values: ["value"], ending: "after reduce"
end

defimpl Enumerable, for: NativePostEffectSource do
  def reduce(%NativePostEffectSource{values: items, ending: ending}, accumulator, reducer) do
    result = traverse(items, accumulator, reducer)
    IO.puts(ending)
    result
  end

  defp traverse(items, accumulator, reducer) do
    Enumerable.List.reduce(items, accumulator, reducer)
  end

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}
end

defmodule NativeChangedReductionResult do
  defstruct values: ["value"]
end

defmodule NativeCleanupSource do
  defstruct [:values, :mode]
end

defimpl Enumerable, for: NativeCleanupSource do
  def reduce(%NativeCleanupSource{values: items, mode: mode}, state, reducer) do
    IO.puts("reduce")
    if mode === "before-error", do: raise("before failed")

    try do
      Enumerable.List.reduce(acquire(items, mode), state, reducer)
    after
      IO.puts("cleanup")
      if mode === "cleanup-error" or mode === "double-error", do: raise("cleanup failed")
    end
  end

  defp acquire(items, mode) do
    IO.puts("acquire")
    if mode === "source-error", do: raise("source failed"), else: items
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}
end

defimpl Enumerable, for: NativeChangedReductionResult do
  def reduce(%NativeChangedReductionResult{values: items}, accumulator, reducer) do
    result = Enumerable.List.reduce(items, accumulator, reducer)
    IO.inspect(result)
    result
  end

  def count(_value), do: {:error, __MODULE__}
  def member?(_value, _item), do: {:error, __MODULE__}
  def slice(_value), do: {:error, __MODULE__}
end

defmodule NativeDelegatedSource do
  defstruct [:mode, :values]
end

defmodule NativeDelegation do
  def traversal(values, state, callback) do
    IO.puts("remote delegate")
    finish(values, state, callback)
  end

  defp finish(values, state, callback) do
    IO.puts("private delegate")
    Enumerable.List.reduce(values, state, callback)
  end
end

defimpl Enumerable, for: NativeDelegatedSource do
  def reduce(%NativeDelegatedSource{mode: "take", values: values}, state, callback) do
    IO.puts("selected delegate")
    NativeDelegation.traversal(values, state, callback)
  end

  def reduce(%NativeDelegatedSource{values: values}, state, callback) do
    IO.puts("direct delegate")
    Enumerable.List.reduce(values, state, callback)
  end

  def count(_), do: {:error, __MODULE__}
  def member?(_, _), do: {:error, __MODULE__}
  def slice(_), do: {:error, __MODULE__}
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
    case System.argv() do
      ["empty"] ->
        source = %NativePostEffectSource{values: [], ending: "empty complete"}
        for item <- source, do: IO.puts(item)

      ["skip"] ->
        source = %NativePostEffectSource{ending: "skip complete"}
        for 7 <- source, do: IO.puts("unreachable")

      ["error"] ->
        for _ <- %NativePostEffectSource{}, do: raise("body failed")

      ["reduce"] ->
        source = %NativePostEffectSource{values: [1, 2], ending: "reduce complete"}
        sum = Enum.reduce(source, 0, fn item, sum ->
          IO.puts(item)
          item + sum
        end)
        IO.puts(sum)

      ["flat"] ->
        nested = Enum.flat_map(["a", "b"], fn label ->
          %NativePostEffectSource{values: [label, label], ending: "inner " <> label}
        end)
        IO.puts(Enum.join(nested))

      _ ->
        for item <- %NativePostEffectSource{}, do: IO.puts(item)
    end
  end

  def result_read do
    for item <- %NativeChangedReductionResult{}, do: IO.puts(item)
  end

  def enumerable_cleanup do
    mode = List.first(System.argv(), "ok")
    values = if mode === "empty", do: [], else: ["item"]
    source = %NativeCleanupSource{values: values, mode: mode}

    result =
      for item <- source, into: %NativeCollectBuffer{} do
        IO.puts("yield")
        if mode === "body-error" or mode === "double-error", do: raise("body failed")
        item
      end

    %NativeCollectBuffer{seed: value} = result
    IO.puts(value)
  end

  def delegated_enum do
    mode = List.first(System.argv(), "take")
    source = %NativeDelegatedSource{mode: mode, values: ["first", "second"]}
    for item <- source do
      IO.puts(item)
    end
    :ok
  end

  def guarded_enum do
    input = List.first(System.argv(), "left")
    mode = if input === "missing", do: nil, else: input
    source = %NativeGuardedSource{mode: mode, left: ["a", "b"], right: ["c"]}
    values = for item <- source do
      IO.puts(item)
      item
    end
    IO.puts(length(values))
  end

  def changing_collector do
    mode = List.first(System.argv(), "all")
    result =
      for word <- ["one", "two", "three"], mode !== "empty", into: %NativeChangingCollector{mode: mode} do
        if mode === "failure" and word === "two", do: raise("collector body failed")
        word
      end

    IO.puts(result)
  end

  def growing_collector do
    for word <- ["one", "two"], into: %NativeGrowingCollector{}, do: word
  end

  def mapping do
    words = Enum.map(mapping_source(), mapping_callback())
    for word <- words, do: IO.puts(word)
    IO.puts(Enum.map([], mapping_callback()) === [])

    IO.puts(Enum.map(1..3, fn value -> if value === 1, do: "first", else: "later" end) === ["first", "later", "later"])
    IO.puts(Enum.map(%{valid: :ready}, fn {key, value} -> {value, key} end) === [{:ready, :valid}])

    source = %NativeGuardedSource{mode: "right", left: ["no"], right: ["y"]}
    IO.puts(Enum.map(source, &byte_size/1) === [1])
    IO.puts(length(Enum.map(System.argv(), &byte_size/1)))
  end

  defp mapping_source do
    IO.puts("source")
    ["a", "b"]
  end

  def filtering do
    IO.puts(Enum.filter(mapping_source(), filtering_callback()) === ["b"])
    IO.puts(Enum.filter([], filtering_callback()) === [])
    IO.puts(Enum.filter(4..1//-1, fn value -> value === 4 or value === 2 end) === [4, 2])
    IO.puts(Enum.filter(%{keep: 3}, fn {_, value} -> value end) === [{:keep, 3}])

    source = %NativeGuardedSource{mode: "right", left: ["no"], right: ["a", "b"]}
    IO.puts(Enum.filter(source, filtering_callback()) === ["b"])
    IO.puts(Enum.filter(System.argv(), fn value -> value !== "skip" end) |> Enum.join("|"))
  end

  defp filtering_callback do
    IO.puts("predicate")

    fn word ->
      IO.puts(word)
      if word === "a", do: nil, else: 0
    end
  end

  def finding_index do
    IO.puts(Enum.find_index(index_source(), index_predicate()))
    IO.puts(Enum.find_index([], index_predicate()))
    IO.puts(Enum.find_index(System.argv(), &(&1 === "hit")))
    IO.puts(Enum.find_index([:tag, 2, "hit"], &(&1 === "hit")))
  end

  def partitioning do
    IO.puts(Enum.split_with(index_source(), index_predicate()) === {["hit"], ["skip", "never"]})
    IO.puts(Enum.split_with([], index_predicate()) === {[], []})
    {matching, remaining} = Enum.split_with(System.argv(), &(&1 === "hit"))
    IO.puts(Enum.join(matching, "|"))
    IO.puts(Enum.join(remaining, "|"))
  end

  def list_layouts do
    values =
      case System.argv() do
        [] -> []
        ["integers"] -> [2, 0, 5]
        words -> words
      end

    Enum.each(values, &IO.puts/1)
    for value when is_integer(value) <- values, do: IO.puts(value + 10)
    IO.puts(Enum.map(values, fn value -> value end) === values)
    IO.puts(Enum.find_index(values, &(&1 === 5 or &1 === "five")))
    {matching, remaining} = Enum.split_with(values, &is_integer/1)
    IO.puts(length(matching))
    IO.puts(length(remaining))
  end

  defp index_source do
    IO.puts("index source")
    ["skip", "hit", "never"]
  end

  defp index_predicate do
    IO.puts("index predicate")

    fn item ->
      IO.puts(item)
      if item === "hit", do: 0, else: nil
    end
  end

  def each do
    IO.puts(Enum.each(mapping_source(), mapping_callback()))
    IO.puts(Enum.each([], mapping_callback()))
    IO.puts(Enum.each(3..1//-1, &IO.puts/1))
    IO.puts(Enum.each(System.argv(), &IO.puts/1))
    chunks = Enum.map(1..3, fn _ -> "+---" end)
    IO.puts(Enum.join(chunks) <> "+")
    IO.puts(Enum.join([]) === "")
    IO.puts(Enum.join(Enum.map(mapping_source(), mapping_callback()), separator()))
  end

  def joining do
    IO.puts(Enum.map(mapping_source(), mapping_callback()) |> Enum.join())
    IO.puts(Enum.join(Enum.map([], mapping_callback())) === "")
    IO.puts(Enum.map(System.argv(), fn word -> word end) |> Enum.join())
    IO.puts(Enum.join(Enum.map([<<0>>, <<255>>, <<>>], fn bytes -> bytes end)) === <<0, 255>>)

    source = %NativeGuardedSource{mode: "right", left: ["no"], right: ["y", "z"]}
    IO.puts(Enum.map(source, fn word -> word end) |> Enum.join())

    try do
      ["first", "stop", "never"]
      |> Enum.map(fn word ->
        IO.puts(word)
        if word === "stop", do: raise("mapper stopped"), else: word
      end)
      |> Enum.join()
    rescue
      RuntimeError -> IO.puts("caught mapper")
    end
  end

  defp separator do
    IO.puts("separator")
    "|"
  end

  defp mapping_callback do
    IO.puts("mapper")
    fn word ->
      IO.puts(word)
      <<"prefix:", word::binary>>
    end
  end

  def reducing do
    result = Enum.reduce(reduction_source(), reduction_seed(), reduction_callback())
    IO.puts(result === <<5::3, 1::3>>)
    IO.puts(Enum.reduce([], reduction_seed(), reduction_callback()) === :empty)
    IO.puts(Enum.reduce(1..3, 0, fn value, _ -> value end))
    IO.puts(Enum.reduce(%{valid: :ready}, :empty, fn entry, _ -> entry end) === {:valid, :ready})

    source = %NativeGuardedSource{mode: "right", left: [<<2::3>>], right: [<<7::3>>]}
    IO.puts(Enum.reduce(source, reduction_seed(), reduction_callback()) === {:first, 7})
    IO.puts(Enum.reduce(System.argv(), "empty", fn value, _ -> value end))
  end

  defp reduction_source do
    IO.puts("source")
    [<<5::3>>, :noise, <<4::3, 0::1>>, <<3::3>>, <<1::3>>]
  end

  defp reduction_seed do
    IO.puts("seed")
    :empty
  end

  defp reduction_callback do
    IO.puts("reducer")

    fn
      <<tag::3>>, :empty -> {:first, tag}
      <<tag::3>>, {:first, first} -> <<first::3, tag::3>>
      <<tag::3>>, <<first::3, _::3>> -> <<first::3, tag::3>>
      _, state -> state
    end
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
