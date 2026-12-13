# Maps: literals, keyword pairs, updates whose map and values expand as one
# call's arguments, and patterns with pinned and literal keys.
defmodule ExpanderCase.Maps do
  def build(k, v), do: {%{k => v, :b => 2}, %{a: k, b: v}, %{}}

  def update(map, v) do
    m = %{map | a: v, b: (w = v) + 1}
    {m, w}
  end

  # The value reads the m from before the update, not the one its map
  # defines.
  def update_reads(map) do
    m = map
    %{(m = Map.put(m, :c, 0)) | a: m}
  end

  def match(%{a: a, b: %{c: c}} = map, key) do
    %{^key => value} = map
    {a, c, value}
  end

  def guarded(x) when x == %{a: 1}, do: :one
  def guarded(%{"k" => v, 1 => w}), do: {v, w}
end
