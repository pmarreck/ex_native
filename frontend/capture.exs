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

  # The Elixir-version-specific boundary. Keep BEAM debug metadata inside this
  # process until it can be normalized into the frontend exchange format.
  defp debug_info!({module, bytecode}) do
    case :beam_lib.chunks(bytecode, [:debug_info]) do
      {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, typespecs}}]}} ->
        {module, Map.put(info, :typespecs, typespecs)}

      _other ->
        raise ArgumentError, "missing supported Elixir debug information for #{inspect(module)}"
    end
  end
end
