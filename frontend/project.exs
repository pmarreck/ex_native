defmodule ExNative.Frontend.Project do
  @moduledoc false
  alias ExNative.Frontend.Capture

  def compile(path) do
    {result, emitted} =
      Code.with_diagnostics(fn ->
        try do
          Mix.start()
          Mix.Project.in_project(:exnative_capture, Path.expand(path), fn _project ->
            Mix.Task.run("loadconfig")
            case Mix.Task.run("compile", ["--return-errors", "--no-listeners"]) do
              {status, diagnostics} when status in [:ok, :noop] ->
                {:ok, modules(path), diagnostics}

              {:error, diagnostics} ->
                {:error, RuntimeError.exception("Mix project compilation failed"), diagnostics}
            end
          end)
        rescue
          error -> {:error, error, []}
        catch
          :exit, {:shutdown, 1} ->
            {:error, RuntimeError.exception("Mix project compilation failed"), []}
        end
      end)

    {result, returned} =
      case result do
        {:ok, modules, diagnostics} ->
          {{:ok, %{modules: modules, script_entry: nil}}, diagnostics}

        {:error, error, diagnostics} ->
          {{:error, error}, diagnostics}
      end

    diagnostics =
      (emitted ++ Enum.map(returned, &normalize_diagnostic/1))
      |> Enum.uniq_by(&{&1.file, &1.position, &1.severity, &1.message})

    {result, diagnostics}
  end

  defp modules(entry_source) do
    config = Mix.Project.config()
    roots = if config[:app], do: [config[:app]], else: Map.keys(Mix.Project.apps_paths() || %{})
    root_paths =
      for app <- roots do
        path =
          if config[:app] do
            Mix.Project.compile_path()
          else
            Path.join([Mix.Project.build_path(), "lib", Atom.to_string(app), "ebin"])
          end
        {app, [path]}
      end
    dependency_paths =
      for dependency <- Mix.Dep.cached(), dependency.app not in roots,
        do: {dependency.app, Mix.Dep.load_paths(dependency)}

    Enum.reduce(root_paths ++ dependency_paths, %{}, fn {app, paths}, modules ->
      files = paths |> Enum.flat_map(&Path.wildcard(Path.join(&1, "*.beam"))) |> Enum.uniq()
      bytecode =
        Enum.flat_map(files, fn file ->
          binary = File.read!(file)
          case :beam_lib.chunks(binary, [:debug_info]) do
            {:ok, {module, [debug_info: {:debug_info_v1, :elixir_erl, _}]}} ->
              [{module, binary}]

            {:ok, {_module, _chunks}} -> []
            {:error, _, reason} -> raise ArgumentError, "invalid project bytecode: #{inspect(reason)}"
          end
        end)

      captured =
        for {module, info} <- Capture.compiled_modules(bytecode), into: %{} do
          info = Map.put(info, :project_source, info.file)
          info = if app in roots, do: Map.put(info, :entry_source, entry_source), else: info
          {module, info}
        end

      Map.merge(modules, captured, fn module, _, _ ->
        raise ArgumentError, "duplicate project or dependency module #{inspect(module)}"
      end)
    end)
  end

  defp normalize_diagnostic(diagnostic) do
    %{
      file: diagnostic.file,
      position: diagnostic.position,
      severity: diagnostic.severity,
      message: diagnostic.message,
      span: Map.get(diagnostic, :span),
      stacktrace: Map.get(diagnostic, :stacktrace, [])
    }
  end
end
