# Kernel's macros as ExNative's own Kernel runs them: if and unless with
# and without else, !, !! and ! of a comparison, && and ||, and and or
# in a body and in a guard, |> into local, remote and unparenthesized
# calls, to_string, <> in a body, a chain and a pattern, in over lists,
# ranges and a variable, and ranges of literals, negated literals and
# variables, with and without a step. Each result's hygiene counters
# follow the expansions before it.
defmodule ExpanderCase.KernelMacros do
  require Integer
  def snapshot(z) do
    binding() = [z: z]
    binding(__MODULE__)
  end

  def append(xs) do
    [x] ++ [2, 3] ++ rest = xs
    [] ++ tail = rest
    {x, tail}
  end

  def scope(z) do
    x = z
    earlier = binding()
    x = :new
    var!(x, :other) = :alternate
    _hidden = :value
    {earlier, binding(), binding(:other), var!(x)}
  end
  def parity(n), do: {Integer.is_even(n), Integer.is_odd(n + 1)}
  def odd(n) when Integer.is_odd(n), do: true
  def odd(_), do: false
  def conditions(x) do
    {if(x, do: 1), if(x, do: 1, else: 2), unless(x, do: 3), unless(x, do: 3, else: 4)}
  end

  def negations(x, y), do: {!x, !!x, !(x == y), !(x < y)}
  def unmatched(text, pattern), do: !(text =~ pattern)

  def short_circuits(x, y), do: {x && y, x || y, x && y || x}

  def strict(x, y), do: {x and y, x or y, x == y and x, x < y or y}

  def guarded(x, y) when is_atom(x) and is_atom(y) or x == y, do: :ok
  def guarded(_, _), do: :error

  def pipes(x), do: x |> first(2) |> String.length() |> Integer.to_string

  defp first(x, _), do: x

  def strings(x, y) do
    {to_string(x), to_string("a"), x <> y, "a" <> x, x <> "b", "a" <> x <> "b" <> y}
  end

  def prefix("pre" <> rest), do: rest

  def memberships(x, list) do
    {x in [1, 2], x in 1..3, x in list}
  end

  def in_guards(x) when x in [1], do: :one
  def in_guards(x) when x in [2, 3], do: :two
  def in_guards(x) when x in [4, 5, 6], do: :three
  def in_guards(x) when x in 7..9, do: :range
  def in_guards(_), do: :none

  def ranges(x, y), do: {1..3, -1..10, 4..0//-3, x..y, x..y//2, 0..x}

  @first -2
  @last 6
  @step 2
  @letters [:a, :b, :c]
  @message "missing"
  def bounds(x), do: {@first..@last, @first..@last//@step, x..@last, @first..x//@step}
  def member(x), do: {x in @letters, x in @first..@last}
  def guarded(x) when x in @letters, do: :letter
  def guarded(x) when x in @first..@last, do: :number
  def guarded(_), do: :other
  def fail, do: raise(@message)
  def edges(x), do: {x in @first..@first, x in @last..@first, @last..@first}
  def once(source), do: :binary.at(source, 0) in @first..@last
  def lookup(x, map), do: x in Map.fetch!(map, :choices)
  def limits(first..last//@step), do: {first, last}
  def limits(first..last), do: {last, first}
  def same(x, first, last) when x == first..last//2, do: true
end
