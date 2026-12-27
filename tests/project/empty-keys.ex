defmodule EmptyKeys do
  # The keys of a map without items are a list that never has an element. Each
  # use has to say so in the generated code, since nothing else gives its type.
  def run do
    IO.inspect(Map.keys(Map.new([])))
    IO.inspect(Enum.reverse(Map.keys(Map.new([]))))
    IO.inspect(Enum.count(Map.keys(Map.new([]))))
    IO.inspect(Enum.sum(Map.keys(Map.new([]))))
    IO.inspect(Enum.sort(Map.keys(Map.new([]))))
    IO.inspect(Enum.to_list(Map.keys(Map.new([]))))
    IO.inspect(length(Map.keys(Map.new([]))))
    IO.inspect(Enum.at(Map.keys(Map.new([])), 0))
    IO.inspect(Enum.fetch(Map.keys(Map.new([])), 0))
    IO.inspect(Enum.member?(Map.keys(Map.new([])), 1))
    IO.inspect(Enum.map(Map.keys(Map.new([])), fn a -> a end))
    IO.inspect(List.first(Map.keys(Map.new([]))))
    IO.inspect(List.last(Map.keys(Map.new([])), :none))
    IO.inspect(Enum.uniq(Map.keys(Map.new([]))))
    IO.inspect(Enum.join(Map.keys(Map.new([])), ","))
    IO.inspect(Enum.empty?(Map.keys(Map.new([]))))
    IO.inspect(Enum.take(Map.keys(Map.new([])), 2))
    IO.inspect(Enum.drop(Map.keys(Map.new([])), 2))
    IO.inspect(Map.keys(Map.new([])) ++ [1])
    IO.inspect(Map.keys(Map.new([])) -- [1])
    IO.inspect(Enum.reduce(Map.keys(Map.new([])), 0, fn a, b -> a + b end))
    IO.inspect(List.to_tuple(Map.keys(Map.new([]))))
    IO.inspect(length(Enum.dedup(Map.keys(Map.new([])))))
    IO.inspect(Enum.reverse(Enum.dedup(Map.keys(Map.new([])))))
    IO.inspect(length(Map.keys(Map.new([])) -- [1]))
    IO.inspect(Enum.reverse([] -- Map.keys(Map.new([]))))
    IO.inspect(Enum.count(Enum.reverse(Enum.uniq(Map.keys(Map.new([]))))))
    IO.inspect(Map.values(Map.new([])))
    IO.inspect(smallest(fn -> Enum.min(Map.keys(Map.new([]))) end))
    IO.inspect(smallest(fn -> Enum.max(Map.values(Map.new([]))) end))
  end

  defp smallest(fun) do
    fun.()
  rescue
    error in Enum.EmptyError -> error.message
  end
end
