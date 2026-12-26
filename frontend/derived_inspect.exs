defmodule ExNative.Frontend.DerivedInspect do
  # What `@derive {Inspect, options}` shows of a struct. The compiler prints
  # such a struct itself, so the implementation that Elixir generated for it
  # is replaced by the names of its fields.

  # `{structs, modules}`: the derived structs of a program and what they
  # show, and the modules without the implementations this replaces. An
  # optional field with a default the compiler cannot compare keeps its
  # implementation, which the compiler then rejects or hides.
  def take(modules) do
    structs =
      for {implementation, info} <- modules,
          {:ok, module} <- [derived(implementation, info)],
          {:ok, shown} <- [shown(implementation, module)],
          into: %{},
          do: {module, {implementation, shown}}

    replaced = for {_module, {implementation, _}} <- structs, do: implementation
    {Map.new(structs, fn {module, {_, shown}} -> {module, shown} end), Map.drop(modules, replaced)}
  end

  # The one struct of Elixir's library that the compiler prints by what it
  # derives.
  def library(URI) do
    {:ok, shown} = shown(Inspect.URI, URI)
    shown
  end

  def library(_module), do: nil

  # Kernel's derive defines inspect/2 in the context of Inspect.
  defp derived(implementation, %{definitions: definitions}) do
    with {_, :def, meta, [{_, _, [], {:__block__, _, body}}]} <-
           List.keyfind(definitions, {:inspect, 2}, 0),
         Inspect <- meta[:context],
         {{:., _, [printer, :inspect_as_struct]}, _, [_, _, _, _]} when printer in [Inspect.Any, Inspect.Map] <-
           List.last(body),
         true <- function_exported?(implementation, :__impl__, 1),
         Inspect <- implementation.__impl__(:protocol) do
      {:ok, implementation.__impl__(:for)}
    else
      _ -> :error
    end
  end

  defp derived(_implementation, _info), do: :error

  defp shown(implementation, module) do
    defaults = module.__struct__()
    fields = Enum.map(module.__info__(:struct), & &1.field) -- [:__exception__]
    # No default equals a new reference.
    marked = Enum.reduce(fields, defaults, &Map.put(&2, &1, make_ref()))
    shown = printed(implementation, marked, fields)

    optional =
      for field <- shown,
          default <- [Map.fetch!(defaults, field)],
          field not in printed(implementation, Map.put(marked, field, default), fields),
          do: {Atom.to_string(field), default_value(default)}

    if Enum.any?(optional, &match?({_, :error}, &1)) do
      :error
    else
      {:ok,
       %{
         shown: Enum.map(shown, &Atom.to_string/1),
         optional: Map.new(optional),
         partial: length(shown) < length(fields)
       }}
    end
  end

  # The fields whose value the implementation inspects, in order.
  defp printed(implementation, struct, fields) do
    owner = self()
    tag = make_ref()

    record = fn value, _options ->
      send(owner, {tag, value})
      "value"
    end

    implementation.inspect(struct, %Inspect.Opts{inspect_fun: record, limit: :infinity})
    values = received(tag)
    Enum.filter(fields, &(Map.fetch!(struct, &1) in values))
  end

  defp received(tag) do
    receive do
      {^tag, value} -> [value | received(tag)]
    after
      0 -> []
    end
  end

  defp default_value(value) when is_atom(value), do: kind("atom", Atom.to_string(value))
  defp default_value(value) when value in -0x8000000000000000..0x7FFFFFFFFFFFFFFF, do: kind("integer", value)
  defp default_value(value) when is_float(value), do: kind("float", value)
  defp default_value(value) when is_binary(value), do: kind("binary", :binary.bin_to_list(value))
  defp default_value(value) when value == %{}, do: %{kind: "empty_map"}
  defp default_value(value) when is_tuple(value), do: items("tuple", Tuple.to_list(value))

  defp default_value(value) when is_list(value) do
    if List.improper?(value), do: :error, else: items("list", value)
  end

  defp default_value(_value), do: :error

  defp items(kind, items) do
    items = Enum.map(items, &default_value/1)
    if :error in items, do: :error, else: kind(kind, items)
  end

  defp kind(kind, value), do: %{kind: kind, value: value}
end
