# SPDX-License-Identifier: Apache-2.0
# SPDX-FileCopyrightText: 2021 The Elixir Team
# SPDX-FileCopyrightText: 2012 Plataformatec
#
# Adapted by ExNative from Elixir's lib/elixir/lib/kernel/parallel_compiler.ex
# (pinned Elixir 1.20.5): the worker that compiles one file, parsing it
# with ExNative's parser, and the end of a compilation cycle, which checks
# the modules and writes their beams.

Code.require_file("original_macro_evidence.exs", __DIR__)
Code.require_file("parser.exs", __DIR__)
Code.require_file("parallel_compiler_report.exs", __DIR__)

defmodule ExNative.Frontend.ParallelCompiler.Worker do
  @moduledoc false
  alias ExNative.Frontend.ParallelCompiler.Report

  ## The worker

  @doc false
  # The body of the process that compiles or requires one file.
  def worker(file, output, dest, cache, parent) do
    Module.ParallelChecker.put(parent, cache)
    :erlang.put(:elixir_compiler_info, {parent, self()})
    :erlang.put(:elixir_compiler_file, file)

    try do
      case output do
        {:compile, _} -> compile_file(file, dest, false, parent)
        :compile -> compile_file(file, dest, true, parent)
        :require -> require_file(file, parent)
      end
    catch
      kind, reason ->
        send(parent, {:file_error, self(), file, {kind, reason, __STACKTRACE__}})
    end

    exit(:shutdown)
  end

  defp compile_file(file, path, force_load?, parent) do
    :erlang.process_flag(:error_handler, Kernel.ErrorHandler)
    :erlang.put(:elixir_compiler_dest, {path, force_load?})
    compile_forms(file, parent)
  end

  defp require_file(file, parent) do
    case :elixir_code_server.call({:acquire, file}) do
      :required ->
        send(parent, {:file_cancel, self()})

      :proceed ->
        compile_forms(file, parent)
        :elixir_code_server.cast({:required, file})
    end
  end

  # :elixir_compiler.file/2 reads the file and parses it with the compiler's
  # parser options before compiling its forms; this parses it with
  # ExNative's parser instead, with the same options and warnings. The
  # tree's default arguments go to the macro evidence of a captured
  # compile, which then need not parse the file again.
  defp compile_forms(file, parent) do
    source = File.read!(file)
    options = [file: file] ++ Code.get_compiler_option(:parser_options)
    forms = ExNative.Frontend.Parser.string_to_quoted!(source, options, :project)
    ExNative.Frontend.OriginalMacroEvidence.parsed(file, forms)
    :elixir_compiler.quoted(forms, file, &each_file(&1, &2, parent))
  end

  defp each_file(file, lexical, parent) do
    ref = Process.monitor(parent)
    send(parent, {:file_ok, self(), ref, file, lexical})

    receive do
      ^ref -> :ok
      {:DOWN, ^ref, _, _, _} -> :ok
    end
  end

  ## The end of a compilation cycle

  @doc false
  def verify_modules(result, compile_warnings, dependent_modules, state) do
    modules = write_module_binaries(result, state.output, state)
    Report.profile(state, "after compile callback", state.after_compile)

    {runtime_warnings, errors} =
      if state.verification? do
        Report.profile(
          state,
          fn -> "group pass check of #{length(modules) + length(dependent_modules)} modules" end,
          fn -> Module.ParallelChecker.verify(state.checker, dependent_modules) end
        )
      else
        {[], []}
      end

    info = %{compile_warnings: Enum.reverse(compile_warnings), runtime_warnings: runtime_warnings}

    case errors do
      [] ->
        {{:ok, modules, info}, state}

      _ ->
        IO.puts(:stderr, "== Type checking failed with errors ==")
        {{:error, errors, info}, state}
    end
  end

  defp write_module_binaries(result, {:compile, path}, state) when map_size(result) > 0 do
    Report.profile(state, "writing modules to disk", fn ->
      File.mkdir_p!(path)
      Code.prepend_path(path)

      # The writes fan out to a pool, which is faster for hundreds of beams.
      pool_size = min(map_size(result), state.schedulers)

      # Each writer gets the timestamp alone, not a copy of the whole state.
      timestamp = state.beam_timestamp
      pool = for _ <- 1..pool_size, do: spawn_link(fn -> write_loop(path, timestamp) end)

      pool_tuple = List.to_tuple(pool)

      {modules, _} =
        Enum.flat_map_reduce(result, 0, fn
          {{:module, module}, {binary, _}}, writer when is_binary(binary) ->
            send(elem(pool_tuple, writer), {:write, module, binary})
            {[module], rem(writer + 1, pool_size)}

          _, writer ->
            {[], writer}
        end)

      refs =
        for pid <- pool do
          ref = Process.monitor(pid)
          send(pid, :done)
          ref
        end

      for ref <- refs do
        receive do
          {:DOWN, ^ref, _, _, _} -> :ok
        end
      end

      modules
    end)
  end

  defp write_module_binaries(result, _output, _state) do
    for {{:module, module}, {binary, _}} when is_binary(binary) <- result, do: module
  end

  defp write_loop(path, timestamp) do
    receive do
      {:write, module, binary} ->
        full_path = Path.join(path, Atom.to_string(module) <> ".beam")
        File.write!(full_path, binary, [:raw])
        if timestamp, do: File.touch!(full_path, timestamp)
        write_loop(path, timestamp)

      :done ->
        :ok
    end
  end
end
