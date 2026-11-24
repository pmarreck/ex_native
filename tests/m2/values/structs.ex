defmodule NativeRecord do
  defstruct id: 0, labels: ["default"]
end

defmodule OtherNativeRecord do
  defstruct id: 0, labels: ["default"]
end

defmodule NativeStructs do
  def main do
    IO.puts(%NativeRecord{}.id)
    IO.puts(List.first(%NativeRecord{}.labels))
    IO.puts(%NativeRecord{}.__struct__)
    IO.puts(read(%NativeRecord{id: 7}))
    IO.puts(%NativeRecord{id: 1} == %NativeRecord{id: 1.0})
    IO.puts(%NativeRecord{id: 1} === %NativeRecord{id: 1.0})
    IO.puts(%NativeRecord{} == %OtherNativeRecord{})
    IO.puts(%NativeRecord{} === %{__struct__: NativeRecord, labels: ["default"], id: 0})
    IO.puts(%{id: 0, labels: ["default"], __struct__: NativeRecord} == %NativeRecord{})
    IO.puts(%NativeRecord{} == %{id: 0, labels: ["default"]})
    IO.puts(%NativeRecord{} == %{__struct__: OtherNativeRecord, labels: ["default"], id: 0})
    IO.puts(List.first([%NativeRecord{id: 9}, %OtherNativeRecord{}], %NativeRecord{}).id)
    IO.puts(Map.get(%{record: %NativeRecord{id: 10}}, :record, %OtherNativeRecord{}).id)
    IO.puts(%NativeRecord{id: mark("first", 11), labels: [mark("second", 12)]}.id)
  end

  def missing, do: %NativeRecord{}.missing
  def updated, do: %NativeRecord{%NativeRecord{} | id: 2}

  defp read(record), do: record.id

  defp mark(label, value) do
    IO.puts(label)
    value
  end
end
