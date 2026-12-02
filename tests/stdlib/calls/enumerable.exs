defmodule StdlibCalls.Enumerable do
  def calls do
    lists = [[], [1], [1, 1.0, :a], [:a, :b, :a], [1 | :tail]]

    ranges =
      for first <- -4..4, last <- -4..4, step <- [-3, -1, 1, 2], do: Range.new(first, last, step)

    maps = [%{}, %{a: 1, b: 2}, %{1 => :integer, 1.0 => :float}, %{__struct__: 1}]

    functions = [
      fn -> :ok end,
      fn value -> value end,
      fn command, reducer -> Enumerable.reduce([1, 2], command, reducer) end
    ]

    sources = lists ++ ranges ++ maps ++ functions

    metadata =
      for source <- sources,
          call <- [{:count, [source]}, {:slice, [source], slice(source)}],
          do: call

    membership =
      for source <- sources,
          member <- [-2, 0, 1, 1.0, :a, {:a, 1}, {:a, 1.0}, {1, :integer}, {1.0, :float}],
          do: {:member?, [source, member]}

    # Map traversal order is unspecified. The reducer retains the multiset
    # in order-independent form. Sequence reductions retain their order.
    reductions =
      for source <- Enum.drop(lists, -1) ++ ranges ++ maps ++ [List.last(functions)],
          command <- [:cont, :halt, :suspend],
          do: {:reduce, [source, {command, []}, reducer(source)], reduction()}

    suspended =
      for source <- [[1, 2, 3], [], 9..1//-2, 1..0//1, List.last(functions)],
          do:
            {:reduce, [source, {:cont, []}, fn item, acc -> {:suspend, [item | acc]} end],
             reduction()}

    metadata ++ membership ++ reductions ++ suspended
  end

  defp slice(source) do
    observed(fn
      {:ok, {:ok, size, slicer}} when is_function(slicer, 1) ->
        {size, :lists.sort(slicer.(source))}

      {:ok, {:ok, 0, slicer}} when source == [] ->
        {0, slicer.(0, 0, 1)}

      {:ok, {:ok, 0, slicer}} when is_function(slicer, 3) ->
        {0, :empty}

      {:ok, {:ok, size, slicer}} when is_function(slicer, 3) ->
        {size, slicer.(0, size, 1), slicer.(0, div(size + 1, 2), 2), slicer.(size - 1, 1, 1)}

      result ->
        result
    end)
  end

  defp reducer(source) when is_map(source) and not is_struct(source),
    do: fn item, acc -> {:cont, :lists.sort([item | acc])} end

  defp reducer(_source), do: fn item, acc -> {:cont, [item | acc]} end

  defp reduction do
    observed(fn
      {:ok, {:suspended, first, resume}} ->
        {:suspended, second, resume} = resume.({:suspend, first})
        {first, second, finish(resume.({:cont, second}))}

      result ->
        result
    end)
  end

  defp finish({:suspended, acc, resume}), do: {acc, resume.({:halt, acc})}
  defp finish(result), do: result

  defp observed(observe) do
    %{setup: fn -> :ok end, observe: observe, normalize: fn {_original, observed} -> observed end}
  end
end
