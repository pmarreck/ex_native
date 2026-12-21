defprotocol Describe do
  @fallback_to_any true
  def label(value, prefix)
  def kind(value)
end

defprotocol Weight do
  def amount(value)
end

defmodule Parcel do
  defstruct [:count]

  defimpl Describe do
    def label(p, prefix), do: {prefix, :box, p.count}
    def kind(_), do: :parcel
  end
end

defimpl Describe, for: [Integer, Float] do
  def label(n, prefix), do: {prefix, :number, n + 1}
  def kind(_), do: :number
end

defimpl Describe, for: Map do
  def label(_map, prefix), do: {prefix, :map}
  def kind(_), do: :map
end

defimpl Describe, for: Any do
  def label(_other, prefix), do: {prefix, :other}
  def kind(_), do: :unknown
end

defimpl Weight, for: Integer do
  def amount(n), do: n + 2
end

defimpl Weight, for: Map do
  def amount(m), do: map_size(m)
end

defmodule CustomProtocol do
  @size Weight.amount(7)

  def run do
    show(1)
    show(2)
    show(3)
    show(4)
    show(5)
    show(6)
    IO.inspect({@size, Weight.amount(9), Weight.amount(%{count: 2})})
    IO.inspect({Weight.impl_for(:other), Weight.impl_for(%Parcel{})})
    IO.inspect({Weight.impl_for(%{__struct__: Integer}), Weight.impl_for(%{__struct__: :Map})})
    tagged = %{__struct__: :Parcel, count: 4}
    IO.inspect({Describe.impl_for(tagged), Describe.label(tagged, :tagged), tagged.__struct__})
    IO.inspect(Describe.__protocol__(:functions))
    IO.inspect({Describe.__protocol__(:module), Describe.__protocol__(:consolidated?)})
    IO.inspect(Describe.__protocol__(:impls))
    IO.inspect({Describe.Integer.__impl__(:protocol), Describe.Float.__impl__(:for)})
    IO.inspect(Weight.behaviour_info(:callbacks))

    try do
      IO.inspect(Weight.amount(:missing))
    rescue
      e in Protocol.UndefinedError -> IO.inspect({e.protocol, e.value, Exception.message(e)})
    end

    try do
      IO.inspect(Weight.impl_for!(%Parcel{count: 8}))
    rescue
      e in Protocol.UndefinedError -> IO.inspect({e.protocol, e.value.count, Exception.message(e)})
    end
  end

  defp show(which) do
    value = case which do
      1 -> %Parcel{count: 5}
      2 -> 6
      3 -> 1.5
      4 -> %{count: 3}
      5 -> %{__struct__: :not_registered}
      _ -> :Parcel
    end
    IO.inspect({Describe.impl_for!(value), Describe.kind(value), Describe.label(value, :item)})
  end
end
