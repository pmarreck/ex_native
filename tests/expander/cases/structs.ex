# Structs in patterns and updates, which need no struct's fields inside a
# function: an alias, a variable or a pinned variable as the name, nested
# structs, and an update whose struct and values expand as one call's
# arguments.
defmodule ExpanderCase.Structs do
  def kind(%Range{first: first, last: last}), do: {:range, first, last}
  def kind(%Date{year: year} = date), do: {:date, year, date}
  def kind(%name{}), do: {:struct, name}
  def kind(other), do: {:other, other}

  def same(%module{} = value, %module{}), do: {:same, value}
  def same(_, _), do: :different

  def pinned(module, value) do
    case value do
      %^module{} -> :pinned
      _ -> :other
    end
  end

  def nested(%MapSet{map: %{} = map}), do: map

  # Elixir ignores a __struct__ key given to a struct, with a warning.
  def keyed(%Range{__struct__: _, first: first}), do: first

  # A struct built outside a pattern holds the defaults of the fields not
  # given, sorted by field and escaped as code, before the given ones.
  def built(year) do
    {%Date{year: year, month: 1, day: 2}, %Inspect.Opts{width: 10}, %Duration{hour: 1},
     %ArgumentError{}, %MapSet{}, %Range{first: 1, last: year, step: 1}, %HashSet{},
     %Version{major: 1, minor: 2, patch: 3}}
  end

  def guarded(date) when date == %Date{year: 2000, month: 1, day: 1}, do: true
  def guarded(_), do: false

  def update(range, last) do
    updated = %Range{range | last: last, step: (step = 1)}
    {updated, step}
  end
end
