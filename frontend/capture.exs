defmodule ExNative.Frontend.Capture do
  @moduledoc """
  M0 capture of original tokens and compiler-expanded Elixir definitions.
  """

  def compile(source, file) when is_binary(source) and is_binary(file) do
    {result, diagnostics} =
      Code.with_diagnostics(fn ->
        try do
          quoted = Code.string_to_quoted!(source, file: file, columns: true, token_metadata: true)
          {:ok, quoted, Code.compile_quoted(quoted, file)}
        rescue
          error -> {:error, error}
        end
      end)

    case result do
      {:ok, quoted, modules} ->
        {{:ok, %{quoted: quoted, modules: Map.new(modules, &debug_info!/1)}}, diagnostics}

      {:error, error} ->
        {{:error, error}, diagnostics}
    end
  end

  def static_struct(module, modules) do
    with %{struct: declared, definitions: definitions} when is_list(declared) <-
           Map.get_lazy(modules, module, fn -> installed_debug_info(module) end),
         {{:__struct__, 0}, :def, meta, [{_, [], [], {:%{}, _, entries}}]} <-
           List.keyfind(definitions, {:__struct__, 0}, 0),
         Kernel <- meta[:context],
         true <- Keyword.keyword?(entries),
         {^module, fields} <- Keyword.pop(entries, :__struct__) do
      {:ok, fields, Enum.map(declared, & &1.field)}
    else
      _ -> :unavailable
    end
  end

  defp installed_debug_info(module) do
    with path when is_list(path) <- :code.which(module),
         {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _}}]}} <-
           :beam_lib.chunks(path, [:debug_info]) do
      info
    else
      _ -> nil
    end
  end

  # The Elixir-version-specific boundary. Keep BEAM debug metadata inside this
  # process until it can be normalized into the frontend exchange format.
  defp debug_info!({module, bytecode}) do
    case :beam_lib.chunks(bytecode, [:debug_info]) do
      {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, typespecs}}]}} ->
        origins = anonymous_origins(bytecode, info.definitions)
        {module, Map.merge(info, %{typespecs: typespecs, anonymous_origins: origins})}

      _other ->
        raise ArgumentError, "missing supported Elixir debug information for #{inspect(module)}"
    end
  end

  defp anonymous_origins(bytecode, definitions) do
    locals =
      case :beam_lib.chunks(bytecode, [:locals]) do
        {:ok, {_, [locals: locals]}} -> locals
        _ -> []
      end

    declared = MapSet.new(definitions, fn {identity, _, _, _} -> identity end)

    Enum.reduce(locals, %{}, fn {name, arity}, acc ->
      with false <- MapSet.member?(declared, {name, arity}),
           {parent, source_arity} <- Code.Identifier.extract_anonymous_fun_parent(name),
           {width, ""} <- Integer.parse(source_arity) do
        origin = %{name: Atom.to_string(name), arity: arity}
        Map.update(acc, {parent, width}, [origin], &[origin | &1])
      else
        _ -> acc
      end
    end)
  end
end
