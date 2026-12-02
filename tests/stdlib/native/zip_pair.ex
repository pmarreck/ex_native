defmodule ZipPairContract do
  def main do
    IO.puts("pair, right exhausted")
    IO.inspect(Enum.to_list(Stream.zip(source(:left, 3), source(:right, 1))))
    IO.puts("pair, left exhausted")
    IO.inspect(Enum.zip(source(:left, 1), source(:right, 3)))
    IO.puts("consumer halt")
    IO.inspect(Enum.take(Stream.zip(source(:left, 4), source(:right, 4)), 1))
    IO.puts("initial halt")
    stream = Stream.zip([], [1])
    IO.inspect({is_function(stream, 2), Enumerable.count(stream), Enumerable.slice(stream)})
    {:halted, []} = Enumerable.reduce(Stream.zip(source(:left, 2), source(:right, 2)), {:halt, []}, &collect/2)
    IO.inspect({:halted, []})
    IO.puts("initial suspend and later halt")
    {:suspended, [], resume} = Enumerable.reduce(Stream.zip(source(:left, 2), source(:right, 2)), {:suspend, []}, &collect/2)
    IO.puts("suspended")
    {:halted, []} = resume.({:halt, []})
    IO.inspect({:halted, []})
    IO.puts("suspend after first value, then resume")
    {:suspended, [], resume} = Enumerable.reduce(Stream.zip(source(:left, 2), source(:right, 2)), {:cont, []}, &pause/2)
    {:suspended, [_], resume} = resume.({:cont, [:continue]})
    {:halted, [:halt]} = resume.({:halt, [:halt]})
    IO.inspect({:halted, [:halt]})
    IO.puts("pair zip_with")
    IO.inspect(Enum.zip_with([1, 2], [3, 4, 5], &sum_pair/2))
    IO.inspect(Enum.to_list(Stream.zip_with(source(:left, 3), [10, 20], &sum_pair/2)))
    IO.puts("reduce pair")
    IO.inspect(Enum.zip_reduce(source(:left, 2), [10, 20, 30], 0, fn left, right, acc ->
      IO.inspect({:reduce, left, right, acc})
      acc + left + right
    end))
    IO.puts("mapper failure")
    fail()
  end

  defp source(label, total) do
    Stream.resource(
      fn -> IO.inspect({:start, label}); 0 end,
      fn index ->
        case index == total do
          true ->
            IO.inspect({:end, label})
            {:halt, index}
          false ->
            IO.inspect({:read, label, index})
            {[index], index + 1}
        end
      end,
      fn index -> IO.inspect({:close, label, index}) end
    )
  end

  defp collect(pair, acc), do: {:cont, [pair | acc]}
  defp pause(pair, acc) do
    IO.inspect({:pair, pair})
    {:suspend, acc}
  end

  defp sum_pair(left, right) do
    IO.inspect({:map, left, right})
    left + right
  end


  defp fail do
    stream = Stream.zip_with(source(:left, 2), source(:right, 2), fn _left, _right ->
      :erlang.error(ArgumentError.exception("zip callback"))
    end)
    Enum.to_list(stream)
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
