defmodule ExNative.Frontend.Capture do
  @moduledoc """
  M0 capture of original tokens and compiler-expanded Elixir definitions.
  """

  def compile(source, file) when is_binary(source) and is_binary(file) do
    Code.with_diagnostics(fn ->
      try do
        quoted = Code.string_to_quoted!(source, file: file, columns: true, token_metadata: true)
        modules = source |> Code.compile_string(file) |> Map.new(&debug_info!/1)
        {:ok, %{quoted: quoted, modules: modules}}
      rescue
        error in [CompileError, SyntaxError, TokenMissingError] ->
          {:error, error}
      end
    end)
  end

  # The Elixir-version-specific boundary. Keep BEAM debug metadata inside this
  # process until it can be normalized into the frontend exchange format.
  defp debug_info!({module, bytecode}) do
    case :beam_lib.chunks(bytecode, [:debug_info]) do
      {:ok, {^module, [debug_info: {:debug_info_v1, :elixir_erl, {:elixir_v1, info, _specs}}]}} ->
        {module, info}

      _other ->
        raise ArgumentError, "missing supported Elixir debug information for #{inspect(module)}"
    end
  end
end
