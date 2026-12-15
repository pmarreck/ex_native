# quote: code that builds quoted code, with its variables' context, the
# imports and aliases it saw, unquote and unquote_splicing (at a list's
# end and before its tail), dotted unquotes, the options location: :keep,
# line, generated, context and bind_quoted, and a quote inside a quote.
defmodule ExpanderCase.Quote do
  alias ExpanderCase.Quote.Target, as: T

  def literal, do: quote(do: 1)
  def variable, do: quote(do: x)
  def call, do: quote(do: foo(1, 2))
  def imported, do: quote(do: elem({1}, 0) + length([]))
  def aliased, do: quote(do: {T, Unknown.Name})
  def remote, do: quote(do: :lists.reverse([1, 2]))
  def block do
    quote do
      a = 1
      a + 1
    end
  end

  def unquoted(value), do: quote(do: unquote(value) + 1)
  def spliced(args), do: quote(do: foo(1, unquote_splicing(args), 2))
  def spliced_tail(args, tail), do: quote(do: [1, unquote_splicing(args) | unquote(tail)])
  def dotted(fun), do: quote(do: :lists.unquote(fun)([1]))
  def dotted_alias(name), do: quote(do: T.unquote(name))
  def kept, do: quote(location: :keep, do: x + 1)
  def lined, do: quote(line: 10, do: x)
  def generated, do: quote(generated: true, do: x)
  def contexted, do: quote(context: Other, do: x)
  def bound(value), do: quote(bind_quoted: [value: value], do: value * 2)
  def not_unquoting, do: quote(unquote: false, do: unquote(x))
  def nested, do: quote(do: quote(do: unquote(x)))
  def capture, do: quote(do: &elem/2)
  def definition, do: quote(do: def(foo(a), do: a))
  def directive, do: quote(do: import(Kernel))
  def map_and_struct, do: quote(do: %{a: 1, b: [2 | 3]})
  def matched(ast) do
    case ast do
      quote(do: x + 1) -> :x_plus_one
      _ -> :other
    end
  end
end

# An import used only within quoted code, which uses it.
defmodule ExpanderCase.QuoteImports do
  import List, only: [first: 1]

  def quoted, do: quote(do: first([1]))
end
