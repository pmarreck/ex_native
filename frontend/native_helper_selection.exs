Code.require_file("native_helper_catalog.exs", __DIR__)

defmodule ExNative.Frontend.NativeHelperSelection do
  @moduledoc false

  @helpers ExNative.Frontend.NativeHelperCatalog.helpers()
  @modules @helpers |> Enum.map(&elem(&1, 1)) |> Enum.uniq()

  def select(definitions) do
    references = Enum.reduce(definitions, %{}, fn definition, references ->
      collect(definition.implementation, references)
    end)

    files =
      for {file, module, methods} <- @helpers,
          {:ok, present} <- [Map.fetch(references, module)],
          methods == :any or Enum.any?(methods, &MapSet.member?(present, &1)),
          uniq: true,
          do: file

    dependencies = [{"io_chardata.ex", "unicode_error.ex"},
                    {"erlang_calendar.ex", "calendar_iso_days.ex"},
                    {"erlang_string_parts.ex", "erlang_string.ex"},
                    {"erlang_uri_paths.ex", "erlang_uri_string.ex"},
                    {"kernel_paths.ex", "access.ex"},
                    {"io_warning.ex", "exception_text.ex"},
                    {"io_warning.ex", "io_ansi_sequences.ex"},
                    {"logger_formatter_configuration.ex", "io_ansi_sequences.ex"},
                    {"logger_formatter.ex", "logger_utils.ex"},
                    {"logger_utils.ex", "logger_metadata.ex"},
                    {"logger_utils.ex", "logger_translator.ex"},
                    {"logger_utils.ex", "io_lib_printable.ex"},
                    {"logger_utils.ex", "io_lib_scan.ex"},
                    {"logger_utils.ex", "erlang_binary.ex"},
                    {"logger_translator.ex", "exception_text.ex"},
                    {"logger_filters.ex", "logger_metadata.ex"},
                    {"logger_metadata.ex", "logger_events.ex"},
                    {"logger_metadata.ex", "logger_api.ex"},
                    {"logger_metadata.ex", "logger_standard_handler.ex"},
                    {"logger_standard_handler.ex", "logger_standard_device.ex"},
                    {"logger_standard_handler.ex", "filename_absolute.ex"}]
    Enum.reduce(dependencies, files, fn {owner, helper}, selected ->
      case owner in selected and helper not in selected do
        true -> selected ++ [helper]
        false -> selected
      end
    end)
    # Helpers compile one file at a time. A prerequisite might already
    # have been selected by an unrelated public call later in the list.
    # logger_config.ex also defines Native.LoggerFilters.
    |> require_before("logger_events.ex", "logger_config.ex")
    |> require_before("logger_standard_handler.ex", "unicode_error.ex")
  end

  defp require_before(files, consumer, dependency) do
    {earlier, remaining} = Enum.split_while(files, &(&1 != consumer))

    case remaining == [] or dependency in earlier do
      true -> files
      false -> earlier ++ [dependency | List.delete(remaining, dependency)]
    end
  end

  defp collect(
         %{kind: "call", module: caller, name: operation,
           args: [%{node: %{kind: "atom", value: atom}}, %{node: %{kind: "atom", value: name}},
                  %{node: %{kind: "integer", decimal: decimal}}]} = node,
         references
       ) when {caller, operation} in [{"erlang", "function_exported"}, {"Kernel", "function_exported?"}] do
    module = String.replace_prefix(atom, "Elixir.", "")

    references =
      with true <- module in @modules,
           {arity, ""} when arity in 0..255 <- Integer.parse(decimal) do
        note(references, module, name, arity)
      else
        _ -> references
      end

    collect_children(node, references)
  end

  defp collect(%{kind: "call", module: module, name: name, args: args} = node, references)
       when module in @modules do
    collect_children(node, note(references, module, name, length(args)))
  end

  defp collect(%{kind: "function_ref", module: module, name: name, arity: arity} = node, references)
       when module in @modules do
    collect_children(node, note(references, module, name, arity))
  end

  defp collect(node, references) when is_map(node), do: collect_children(node, references)
  defp collect(nodes, references) when is_list(nodes), do: Enum.reduce(nodes, references, &collect/2)
  defp collect(_leaf, references), do: references

  defp collect_children(node, references),
    do: :maps.fold(fn _key, value, references -> collect(value, references) end, references, node)

  defp note(references, module, name, arity) do
    entry = {name, arity}
    Map.update(references, module, MapSet.new([entry]), &MapSet.put(&1, entry))
  end
end
