defmodule NativeRequiredEntry do
  @enforce_keys [:name]
  defstruct [:name, count: 0]
end

defmodule NativeOrderedKeys do
  @enforce_keys [:second, :first]
  defstruct [:first, :second]
end

defmodule NativeOptionalEntry do
  defstruct count: 0
end

defmodule NativeWrongTag do
  def __struct__(_), do: %{__struct__: :different, value: 9}
end

defmodule NativeMissingTag do
  def __struct__(_), do: %{value: 9}
end

defmodule NativeNonAtomTag do
  def __struct__(_), do: %{__struct__: 9}
end

defmodule NativeNonMap do
  def __struct__(_), do: :unavailable
end

defmodule NativeCustomConstructor do
  def __struct__(fields), do: %{__struct__: __MODULE__, value: fields}
end

defmodule NativeDynamicStructContract do
  def main do
    entry = %NativeRequiredEntry{name: :first}
    IO.inspect({:unchanged, Kernel.struct!(entry) === entry})
    repeated = update(entry, [{:count, 1}, {:__struct__, :ignored}, {:count, 2}])
    IO.inspect({:duplicate_fields, repeated, entry})
    IO.inspect({:map_fields, update(entry, %{count: "new", name: :updated})})
    IO.inspect({:missing_update, unknown_update(entry)})
    IO.inspect({:constructed, construct(%{name: :given, count: 2})})
    IO.inspect({:missing_required, required_constructor()})
    IO.inspect({:required_order, invalid_constructor(NativeOrderedKeys, [])})
    IO.inspect({:missing_constructor_key, unknown_constructor()})
    IO.inspect({:overwritten_constructor_tag,
      invalid_constructor(NativeRequiredEntry, [name: :given, __struct__: :different])})
    IO.inspect({:wrong_tag, invalid_constructor(NativeWrongTag, [])})
    IO.inspect({:missing_tag, invalid_constructor(NativeMissingTag, [])})
    IO.inspect({:non_atom_tag, invalid_constructor(NativeNonAtomTag, [])})
    IO.inspect({:non_map, invalid_constructor(NativeNonMap, [])})
    custom = construct_module(NativeCustomConstructor, value: 7)
    IO.inspect({:custom_constructor, custom.value})
    IO.inspect({:optional_constructor, construct_module(NativeOptionalEntry, count: 11)})
    IO.puts("completed")
  end

  defp update(entry, fields), do: Kernel.struct!(entry, fields)
  defp construct(fields), do: construct_module(NativeRequiredEntry, fields)
  defp construct_module(module, fields), do: Kernel.struct!(module, fields)

  defp unknown_update(entry) do
    update(entry, [{:unknown, 10}])
  rescue
    error in KeyError -> {error.key, error.term === entry, error.message}
  end

  defp required_constructor do
    construct([])
  rescue
    error in ArgumentError -> error.message
  end

  defp unknown_constructor do
    construct([name: :given, unknown: 10])
  rescue
    error in KeyError -> {error.key, error.term, error.message}
  end

  defp invalid_constructor(module, fields) do
    _ = construct_module(module, fields)
    :unexpected_success
  rescue
    error in ArgumentError -> error.message
  end
end
