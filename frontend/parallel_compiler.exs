# SPDX-License-Identifier: Apache-2.0
# SPDX-FileCopyrightText: 2021 The Elixir Team
# SPDX-FileCopyrightText: 2012 Plataformatec
#
# Adapted by ExNative from Elixir's lib/elixir/lib/kernel/parallel_compiler.ex
# (pinned Elixir 1.20.5): its public functions and the start of a
# compilation. The worker and the end of a cycle are in
# parallel_compiler_worker.exs, the scheduler's loop in
# parallel_compiler_loop.exs and its reports in parallel_compiler_report.exs.

Code.require_file("parallel_compiler_report.exs", __DIR__)
Code.require_file("parallel_compiler_worker.exs", __DIR__)
Code.require_file("parallel_compiler_loop.exs", __DIR__)

defmodule ExNative.Frontend.ParallelCompiler do
  @moduledoc """
  The scheduler that compiles a project's Elixir files, in place of
  `Kernel.ParallelCompiler`, with the same public functions and behavior,
  except that each file is parsed with ExNative's own parser
  (`ExNative.Frontend.Parser`) before Elixir's compiler compiles its forms
  (`:elixir_compiler.quoted/3`), where Elixir's scheduler has Elixir's
  compiler read and parse the file (`:elixir_compiler.file/2`).

  `install/0` replaces `Kernel.ParallelCompiler` in this VM with delegates
  to this module, so that Mix's Elixir compiler, which calls
  `Kernel.ParallelCompiler.compile_to_path/3` for the root project and
  every Mix dependency, compiles them with this scheduler
  (docs/plan_context/native-frontend.md, step 3).
  """

  alias ExNative.Frontend.ParallelCompiler.{Loop, Report}

  @delegated [
    async: 1,
    pmap: 2,
    compile: 1,
    compile: 2,
    compile_to_path: 2,
    compile_to_path: 3,
    require: 1,
    require: 2,
    print_warning: 1,
    files: 1,
    files: 2,
    files_to_path: 2,
    files_to_path: 3
  ]

  @doc """
  Replaces `Kernel.ParallelCompiler` in this VM with a module of the same
  name whose public functions delegate to this one. Idempotent.
  """
  def install do
    if function_exported?(Kernel.ParallelCompiler, :__exnative_scheduler__, 0) do
      :ok
    else
      {:module, _} = :code.ensure_loaded(Kernel.ParallelCompiler)

      # Every public function of Elixir's scheduler must have a delegate, or a
      # caller would find it undefined once the module is replaced.
      case Kernel.ParallelCompiler.__info__(:functions) -- @delegated do
        [] ->
          :ok

        missing ->
          raise "the scheduler lacks Kernel.ParallelCompiler functions #{inspect(missing)}"
      end

      delegates =
        for {name, arity} <- @delegated do
          arguments = Macro.generate_arguments(arity, __MODULE__)

          quote do
            def unquote(name)(unquote_splicing(arguments)),
              do: ExNative.Frontend.ParallelCompiler.unquote(name)(unquote_splicing(arguments))
          end
        end

      body =
        quote do
          @moduledoc false
          def __exnative_scheduler__, do: ExNative.Frontend.ParallelCompiler
          unquote_splicing(delegates)
        end

      previous = Code.get_compiler_option(:ignore_module_conflict)
      Code.put_compiler_option(:ignore_module_conflict, true)

      try do
        Module.create(Kernel.ParallelCompiler, body, Macro.Env.location(__ENV__))
      after
        Code.put_compiler_option(:ignore_module_conflict, previous)
      end

      :ok
    end
  end

  ## Tasks within a file being compiled

  def async(fun) when is_function(fun, 0) do
    {ref, task} = inner_async(fun)
    send(task.pid, ref)
    task
  end

  defp inner_async(fun) do
    case :erlang.get(:elixir_compiler_info) do
      {compiler_pid, file_pid} ->
        ref = make_ref()
        file = :erlang.get(:elixir_compiler_file)
        dest = :erlang.get(:elixir_compiler_dest)
        {:error_handler, error_handler} = :erlang.process_info(self(), :error_handler)
        {_parent, cache} = Module.ParallelChecker.get()

        task =
          Task.async(fn ->
            Module.ParallelChecker.put(compiler_pid, cache)
            :erlang.put(:elixir_compiler_info, {compiler_pid, file_pid})
            :erlang.put(:elixir_compiler_file, file)
            dest != :undefined and :erlang.put(:elixir_compiler_dest, dest)
            :erlang.process_flag(:error_handler, error_handler)

            receive do
              ^ref -> fun.()
            end
          end)

        send(compiler_pid, {:async, task.pid})
        {ref, task}

      :undefined ->
        raise ArgumentError,
              "cannot spawn parallel compiler task because " <>
                "the current file is not being compiled/required"
    end
  end

  def pmap(collection, fun) when is_function(fun, 1) do
    ref = make_ref()
    refs_tasks = Enum.map(collection, fn item -> inner_async(fn -> fun.(item) end) end)

    # The compiler learns what this file waits on before the tasks start,
    # which keeps compilation deterministic.
    {compiler_pid, file_pid} = :erlang.get(:elixir_compiler_info)
    defining = :elixir_module.compiler_modules()
    on = Enum.map(refs_tasks, fn {_ref, %{pid: pid}} -> pid end)
    send(compiler_pid, {:waiting, :pmap, self(), ref, file_pid, nil, on, defining, :raise})

    tasks =
      Enum.map(refs_tasks, fn {ref, task} ->
        send(task.pid, ref)
        task
      end)

    result = Task.await_many(tasks, :infinity)
    send(compiler_pid, {:available, :pmap, on})

    # Continue only when the compiler allows it, which bounds parallelism.
    receive do
      {^ref, _} -> result
    end
  end

  ## Compiling and requiring files

  def compile(files, options \\ []) when is_list(options) do
    spawn_workers(files, :compile, options)
  end

  def compile_to_path(files, path, options \\ []) when is_binary(path) and is_list(options) do
    spawn_workers(files, {:compile, path}, Keyword.put(options, :dest, path))
  end

  def require(files, options \\ []) when is_list(options) do
    spawn_workers(files, :require, options)
  end

  def print_warning({file, location, warning}) do
    :elixir_errors.print_warning(location, file, warning)
  end

  # Kept, though Elixir deprecates them, so that the replacement has every
  # public function of Kernel.ParallelCompiler.
  def files(files, options \\ []) when is_list(options) do
    case spawn_workers(files, :compile, options) do
      {:ok, modules, _} -> modules
      {:error, _, _} -> exit({:shutdown, 1})
    end
  end

  def files_to_path(files, path, options \\ []) when is_binary(path) and is_list(options) do
    case spawn_workers(files, {:compile, path}, options) do
      {:ok, modules, _} -> modules
      {:error, _, _} -> exit({:shutdown, 1})
    end
  end

  defp spawn_workers(files, output, options) do
    {:module, _} = :code.ensure_loaded(Kernel.ErrorHandler)

    schedulers =
      Keyword.get_lazy(options, :max_concurrency, fn ->
        max(:erlang.system_info(:schedulers_online), 2)
      end)

    {:ok, cache} = Module.ParallelChecker.start_link(options)

    {status, modules_or_errors, info} =
      try do
        run(schedulers, cache, files, output, options)
      after
        Module.ParallelChecker.stop(cache)
      end

    if Keyword.get(options, :return_diagnostics, false) do
      {status, modules_or_errors, info}
    else
      IO.warn(
        "you must pass return_diagnostics: true when invoking Kernel.ParallelCompiler functions"
      )

      to_tuples = &Enum.map(&1, fn diag -> {diag.file, diag.position, diag.message} end)

      modules_or_errors =
        if status == :ok, do: modules_or_errors, else: to_tuples.(modules_or_errors)

      {status, modules_or_errors, to_tuples.(info.runtime_warnings ++ info.compile_warnings)}
    end
  end

  defp run(schedulers, checker, files, output, options) do
    threshold = Keyword.get(options, :long_compilation_threshold, 10) * 1000
    timer_ref = :erlang.send_after(threshold, self(), :threshold_check)

    purge_compiler_modules =
      if Keyword.get(options, :purge_compiler_modules, false) do
        fn -> :elixir_code_server.cast(:purge_compiler_modules) end
      else
        fn -> :ok end
      end

    state = %{
      beam_timestamp: Keyword.get(options, :beam_timestamp),
      dest: Keyword.get(options, :dest),
      after_compile: Keyword.get(options, :after_compile, fn -> :ok end),
      each_cycle: Keyword.get(options, :each_cycle, fn -> {:runtime, [], []} end),
      each_file: options |> Keyword.get(:each_file, fn _, _ -> :ok end) |> each_file(),
      each_long_compilation: Keyword.get(options, :each_long_compilation, fn _file -> :ok end),
      each_module: Keyword.get(options, :each_module, fn _file, _module, _binary -> :ok end),
      profile: Report.profile_init(Keyword.get(options, :profile)),
      output: output,
      timer_ref: timer_ref,
      long_compilation_threshold: threshold,
      schedulers: schedulers,
      checker: checker,
      verification?: Keyword.get(options, :verification, true),
      purge_compiler_modules: purge_compiler_modules
    }

    {outcome, state} = Loop.spawn_workers(files, %{}, %{}, [], %{}, [], [], state)

    # A timer that already fired has its message on the way.
    if Process.cancel_timer(state.timer_ref) == false do
      receive do: (:threshold_check -> :ok)
    end

    outcome
  end

  defp each_file(fun) when is_function(fun, 1), do: fn file, _ -> fun.(file) end
  defp each_file(fun) when is_function(fun, 2), do: fun
end
