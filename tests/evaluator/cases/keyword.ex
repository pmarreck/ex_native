# Keyword's fetch, get, delete and pop, which macros call as they build
# code, on keys present once, more than once and not at all, and the
# raise for an argument that is not a list.
defmodule EvalCase.KeywordRead do
  def run do
    list = [a: 1, b: 2, a: 3]

    {Keyword.fetch(list, :a), Keyword.fetch(list, :c), Keyword.get(list, :b),
     Keyword.get(list, :c), Keyword.get(list, :c, :default)}
  end
end

defmodule EvalCase.KeywordChange do
  def run do
    list = [a: 1, b: 2, a: 3]

    {Keyword.delete(list, :a), Keyword.delete(list, :c), Keyword.pop(list, :a),
     Keyword.pop(list, :c), Keyword.pop(list, :c, 0)}
  end
end

defmodule EvalCase.KeywordRaises do
  def run, do: fetch(:not_a_list)

  defp fetch(value), do: Keyword.fetch(value, :a)
end
