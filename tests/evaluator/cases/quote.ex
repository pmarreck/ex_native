# Quoted code built as it runs: unquoted values, lists spliced in at a
# list's end and before its tail, dotted unquotes naming a function, an
# alias or a call, a definition named by unquote, which takes the quote's
# context, bind_quoted and location: :keep.
defmodule EvalCase.Quote do
  def run do
    value = id(41)
    args = id([1, 2])
    [
      quote(do: unquote(value) + 1),
      quote(do: foo(0, unquote_splicing(args), 3)),
      quote(do: [unquote_splicing(args)]),
      quote(do: [0, unquote_splicing(args) | unquote(id(:tail))]),
      quote(do: [0, unquote_splicing(args) | unquote(id([9]))]),
      quote(do: :lists.unquote(id(:reverse))([1])),
      quote(do: Kernel.unquote(id(Elixir.String))),
      quote(do: Kernel.unquote(id(:node))),
      quote(do: Kernel.unquote(id(quote(do: elem({1}, 0))))),
      quote(do: Kernel.unquote(id(quote(do: x)))),
      quote(do: Kernel.unquote(id(:def))(unquote(id(quote(do: f(a)))))),
      quote(do: Kernel.unquote(id({:__aliases__, [], [:Nested, :Name]}))),
      quote(bind_quoted: [value: value], do: value * 2),
      quote(location: :keep, do: unquote(value))
    ]
  end

  defp id(x), do: x
end
