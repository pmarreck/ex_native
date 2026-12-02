# Usage: elixir inventory.exs OTP_SOURCE OUTPUT_DIRECTORY
# OTP_SOURCE is the exact source used by the Nix Erlang derivation.
defmodule ErlangStdlibInventory do
  @otp "28.5.0.8"
  @stdlib ~c"7.3.0.3"

  def run(source, output) do
    assert_release!()
    {:ok, modules} = :application.get_key(:stdlib, :modules)
    source_app = Path.join(source, "lib/stdlib/src/stdlib.app.src")
    {:ok, [{:application, :stdlib, attrs}]} = :file.consult(source_app)
    true = Enum.sort(modules) == Enum.sort(Keyword.fetch!(attrs, :modules))
    docs_config = Path.join(source, "lib/stdlib/doc/docs.exs")
    {config, []} = Code.eval_file(docs_config)
    grouped_modules = config |> Keyword.fetch!(:groups_for_modules) |> Keyword.values() |> List.flatten()
    File.mkdir_p!(output)

    {module_rows, entity_rows} =
      modules |> Enum.sort() |> Enum.map(&module_rows(&1, grouped_modules)) |> Enum.unzip()

    write_tsv(output, "modules.tsv", ~w(module visibility grouped), module_rows)
    rows = Enum.concat(entity_rows)
    write_tsv(output, "entities.tsv", ~w(module kind function arity visibility), rows)

    functions = Enum.filter(rows, &match?([_, :function, _, _, _], &1))
    candidates = Enum.filter(functions, &match?([_, _, _, _, :review], &1))
    write_tsv(output, "review.tsv", ~w(module kind function arity visibility), candidates)
    public = Enum.filter(functions, &match?([_, _, _, _, kind] when kind in [:public, :equivalent], &1))
    write_tsv(output, "public-functions.tsv", ~w(module kind function arity visibility), public)

    IO.puts("OTP #{@otp} stdlib #{@stdlib}, #{length(modules)} packaged modules")
    IO.inspect(Enum.frequencies_by(module_rows, &Enum.at(&1, 1)), label: "Modules")
    IO.inspect(Enum.frequencies_by(functions, &List.last/1), label: "Exported functions")
    IO.puts("#{length(public)} public function arities in #{length(Enum.uniq_by(public, &hd/1))} modules")
    IO.inspect(grouped_modules -- modules, label: "Documentation grouping aliases outside stdlib.app")
    if candidates != [] or Enum.any?(module_rows, &match?([_, :review, _], &1)) do
      raise "unresolved stdlib documentation visibility; inspect #{output}/modules.tsv and #{output}/review.tsv"
    end
  end

  defp assert_release! do
    version_file = Path.join([:code.root_dir(), "releases", :erlang.system_info(:otp_release), "OTP_VERSION"])
    @otp = version_file |> File.read!() |> String.trim()
    :ok = case :application.load(:stdlib) do
      {:error, {:already_loaded, :stdlib}} -> :ok
      other -> other
    end
    {:ok, @stdlib} = :application.get_key(:stdlib, :vsn)
  end

  defp module_rows(module, grouped_modules) do
    {:docs_v1, _, :erlang, _, doc, _, entries} = Code.fetch_docs(module)
    {:ok, {^module, [exports: exports]}} = :beam_lib.chunks(:code.which(module), [:exports])
    docs_by_id = Map.new(entries, fn {id, _, _, _, _} = entry -> {id, entry} end)
    true = map_size(docs_by_id) == length(entries)

    grouped = module in grouped_modules
    visibility = case doc do
      :hidden when not grouped -> :internal
      :hidden -> :review
      :none when grouped -> :public
      :none -> :review
      content when is_map(content) -> :public
    end

    entities =
      Enum.map(exports, fn {name, arity} ->
        id = {:function, name, arity}
        status = function_status(visibility, name, Map.get(docs_by_id, id))
        [module, :function, name, arity, status]
      end)

    callbacks_and_types =
      for {{kind, name, arity}, _, _, content, metadata} <- entries, kind != :function do
        [module, kind, name, arity, visibility_for_doc(visibility, content, metadata)]
      end

    documented_exports =
      for {{:function, name, arity}, _, _, content, metadata} <- entries,
          visibility_for_doc(visibility, content, metadata) in [:public, :equivalent],
          do: {name, arity}
    [] = documented_exports -- exports
    {[module, visibility, grouped], Enum.sort(entities ++ callbacks_and_types)}
  end

  defp function_status(_, :module_info, _), do: :module_metadata
  defp function_status(_, :behaviour_info, nil), do: :behavior_metadata
  defp function_status(:internal, _, _), do: :internal_module
  defp function_status(_, _, nil), do: :review
  defp function_status(module, _, {_, _, _, doc, metadata}), do: visibility_for_doc(module, doc, metadata)

  defp visibility_for_doc(:internal, _, _), do: :internal_module
  defp visibility_for_doc(_, :hidden, _), do: :hidden
  defp visibility_for_doc(_, :none, %{equiv: equiv}) when is_binary(equiv), do: :equivalent
  defp visibility_for_doc(_, :none, _), do: :review
  defp visibility_for_doc(_, content, _) when is_map(content), do: :public

  defp write_tsv(output, name, header, rows) do
    contents = Enum.map_join([header | rows], "", &(Enum.join(&1, "\t") <> "\n"))
    File.write!(Path.join(output, name), contents)
  end
end

[source, output] = System.argv()
ErlangStdlibInventory.run(source, output)
