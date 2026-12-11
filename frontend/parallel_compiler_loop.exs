# SPDX-License-Identifier: Apache-2.0
# SPDX-FileCopyrightText: 2021 The Elixir Team
# SPDX-FileCopyrightText: 2012 Plataformatec
#
# Adapted by ExNative from Elixir's lib/elixir/lib/kernel/parallel_compiler.ex
# (pinned Elixir 1.20.5): the scheduler's loop, which spawns and releases
# workers, answers the messages Elixir's compiler sends while it compiles,
# and resolves deadlocks.

Code.require_file("parallel_compiler_report.exs", __DIR__)
Code.require_file("parallel_compiler_worker.exs", __DIR__)

defmodule ExNative.Frontend.ParallelCompiler.Loop do
  @moduledoc false
  alias ExNative.Frontend.ParallelCompiler.{Report, Worker}

  # As many workers run as there are schedulers; the rest wait.
  def spawn_workers(
        queue,
        spawned,
        waiting,
        files,
        result,
        warnings,
        errors,
        %{schedulers: schedulers} = state
      )
      when map_size(spawned) - map_size(waiting) >= schedulers do
    wait_for_messages(queue, spawned, waiting, files, result, warnings, errors, state)
  end

  # A waiting worker released with its answer.
  def spawn_workers([{pid, found} | t], spawned, waiting, files, result, warnings, errors, state) do
    {files, waiting} =
      case Map.pop(waiting, pid) do
        {%{kind: kind, ref: ref, file_pid: file_pid, on: on}, waiting} ->
          send(pid, {ref, found})
          {Report.update_timing(files, file_pid, {:waiting, kind, on}), waiting}

        {nil, waiting} ->
          # A waiting process that died, such as an async task, is gone.
          {files, waiting}
      end

    spawn_workers(t, spawned, waiting, files, result, warnings, errors, state)
  end

  def spawn_workers([file | queue], spawned, waiting, files, result, warnings, errors, state) do
    %{output: output, dest: dest, checker: cache} = state
    parent = self()
    file = Path.expand(file)
    {pid, ref} = :erlang.spawn_monitor(fn -> Worker.worker(file, output, dest, cache, parent) end)

    file_data = %{
      pid: pid,
      ref: ref,
      file: file,
      timestamp: System.monotonic_time(),
      compiling: 0,
      waiting: [],
      warned: false
    }

    spawn_workers(
      queue,
      Map.put(spawned, ref, pid),
      waiting,
      [file_data | files],
      result,
      warnings,
      errors,
      state
    )
  end

  # Nothing queued, running or waiting: the cycle is over.
  def spawn_workers([], spawned, waiting, files, result, warnings, errors, state)
      when map_size(spawned) == 0 and map_size(waiting) == 0 do
    Enum.each(errors, fn {diagnostic, read_snippet} ->
      :elixir_errors.print_diagnostic(diagnostic, read_snippet)
    end)

    [] = files

    cycle_return =
      Report.profile(state, "cycle resolution", fn -> each_cycle_return(state.each_cycle.()) end)

    state = Report.cycle_timing(result, state)

    case cycle_return do
      {:runtime, dependent_modules, extra_warnings} ->
        state.purge_compiler_modules.()
        Worker.verify_modules(result, extra_warnings ++ warnings, dependent_modules, state)

      {:compile, [], extra_warnings} ->
        state.purge_compiler_modules.()
        Worker.verify_modules(result, extra_warnings ++ warnings, [], state)

      {:compile, more, extra_warnings} ->
        spawn_workers(more, %{}, %{}, [], result, extra_warnings ++ warnings, errors, state)
    end
  end

  # One worker, and it waits: release it.
  def spawn_workers([], spawned, waiting, files, result, warnings, errors, state)
      when map_size(waiting) == map_size(spawned) and map_size(waiting) == 1 do
    {pid, _, _iterator} = :maps.next(:maps.iterator(waiting))
    spawn_workers([{pid, :not_found}], spawned, waiting, files, result, warnings, errors, state)
  end

  # Every worker waits: a possible deadlock. Workers are released in this
  # order, so that a typo is not taken for a deadlock:
  #
  #   1. Code.ensure_compiled/1 checks of a module nothing defines (soft);
  #   2. Code.ensure_compiled/1 checks of a module something defines (soft);
  #   3. struct, import, require and ensure_compiled! checks of a module
  #      nothing defines (hard);
  #   4. modules nothing defines;
  #
  # and what remains is reported as a deadlock.
  def spawn_workers([], spawned, waiting, files, result, warnings, errors, state)
      when map_size(waiting) == map_size(spawned) do
    deadlocked =
      Report.profile(state, "deadlock resolution", fn ->
        waiting_list = Map.to_list(waiting)

        deadlocked(waiting_list, :soft, false) ||
          deadlocked(waiting_list, :soft, true) ||
          deadlocked(waiting_list, :hard, false) ||
          without_definition(waiting_list, files)
      end)

    if deadlocked do
      spawn_workers(deadlocked, spawned, waiting, files, result, warnings, errors, state)
    else
      Report.return_error(warnings, errors, state, fn ->
        Report.handle_deadlock(waiting, files)
      end)
    end
  end

  # Nothing queued, and some workers still run.
  def spawn_workers([], spawned, waiting, files, result, warnings, errors, state) do
    wait_for_messages([], spawned, waiting, files, result, warnings, errors, state)
  end

  defp each_cycle_return({kind, modules, warnings}), do: {kind, modules, warnings}

  defp each_cycle_return(other) do
    IO.warn(
      "the :each_cycle callback must return a tuple of format {:compile | :runtime, modules, warnings}"
    )

    case other do
      {kind, modules} -> {kind, modules, []}
      modules when is_list(modules) -> {:compile, modules, []}
    end
  end

  # The leaves of the dependency graph: workers waiting on a module that no
  # waiting worker defines. Not every file has been compiled yet, so a file
  # may define it later.
  defp without_definition(waiting_list, files) do
    sorted_or_nil(
      for %{pid: file_pid} <- files,
          {pid, %{file_pid: ^file_pid, on: on}} <- waiting_list,
          is_atom(on) and not defining?(on, waiting_list),
          do: {pid, :not_found}
    )
  end

  defp deadlocked(waiting_list, type, defining?) do
    sorted_or_nil(
      for {pid, %{on: on, deadlock: ^type}} <- waiting_list,
          is_atom(on) and defining?(on, waiting_list) == defining?,
          do: {pid, :deadlock}
    )
  end

  defp defining?(on, waiting_list) do
    Enum.any?(waiting_list, fn {_, %{defining: defining}} -> on in defining end)
  end

  defp sorted_or_nil([]), do: nil
  defp sorted_or_nil([_ | _] = list), do: Enum.sort(list)

  ## Messages

  defp wait_for_messages(queue, spawned, waiting, files, result, warnings, errors, state) do
    %{output: output} = state

    # Like Elixir's, the loop runs in the caller's process and leaves any
    # other message in its mailbox. A change to the compile protocol can come
    # only with a newer pinned Elixir, whose move reruns the scheduler oracle
    # under the idle limit (docs/plan_context/native-frontend.md, step 3).
    receive do
      {:async, pid} ->
        ref = Process.monitor(pid)

        wait_for_messages(
          queue,
          Map.put(spawned, ref, pid),
          waiting,
          files,
          result,
          warnings,
          errors,
          state
        )

      {:available, kind, on} ->
        {available, result} = update_result(result, kind, on, :done)

        spawn_workers(
          available ++ queue,
          spawned,
          waiting,
          files,
          result,
          warnings,
          errors,
          state
        )

      {{:module_loaded, module}, _ref, _type, _pid, _reason} ->
        result =
          Map.update!(result, {:module, module}, fn {binary, _loader} -> {binary, true} end)

        spawn_workers(queue, spawned, waiting, files, result, warnings, errors, state)

      {:module_available, child, ref, file, module, binary, loaded?} ->
        state.each_module.(file, module, binary)
        send(child, {ref, :ack})

        {available, load_status} =
          case Map.get(result, {:module, module}) do
            [_ | _] = pids when loaded? ->
              {Enum.map(pids, &{&1, :found}), loaded?}

            # Written to disk, a module is loaded only when others wait for it.
            [_ | _] = pids ->
              pid = load_module(module, binary, state.dest)
              {Enum.map(pids, &{&1, {:loading, pid}}), pid}

            _ ->
              {[], loaded?}
          end

        result = Map.put(result, {:module, module}, {binary, load_status})

        spawn_workers(
          available ++ queue,
          spawned,
          waiting,
          files,
          result,
          warnings,
          errors,
          state
        )

      # Requiring files resolves no dependencies between them.
      {:waiting, _kind, child, ref, _file_pid, _position, _on, _defining, _deadlock}
      when output == :require ->
        send(child, {ref, :not_found})
        spawn_workers(queue, spawned, waiting, files, result, warnings, errors, state)

      {:waiting, kind, child_pid, ref, file_pid, position, on, defining, deadlock} ->
        # Something already available, or a wait on what the worker itself
        # defines (answered :found so that it fails with a clear error), is
        # answered at once.
        available_or_pending = Map.get(result, {kind, on}, [])

        {waiting, files, result} =
          if not is_list(available_or_pending) or on in defining do
            {reply, result} = load_pending(kind, on, result, state)
            send(child_pid, {ref, reply})
            {waiting, files, result}
          else
            waiting =
              Map.put(waiting, child_pid, %{
                kind: kind,
                ref: ref,
                file_pid: file_pid,
                position: position,
                on: on,
                defining: defining,
                deadlock: deadlock
              })

            files = Report.update_timing(files, file_pid, :compiling)
            {waiting, files, Map.put(result, {kind, on}, [child_pid | available_or_pending])}
          end

        spawn_workers(queue, spawned, waiting, files, result, warnings, errors, state)

      :threshold_check ->
        files =
          for data <- files do
            if data.warned or Map.has_key?(waiting, data.pid) do
              data
            else
              data
              |> Report.update_timing(:compiling)
              |> Report.maybe_warn_long_compilation(state)
            end
          end

        timer_ref = :erlang.send_after(state.long_compilation_threshold, self(), :threshold_check)

        spawn_workers(queue, spawned, waiting, files, result, warnings, errors, %{
          state
          | timer_ref: timer_ref
        })

      {:diagnostic, %{severity: :warning, file: file} = diagnostic, read_snippet} ->
        :elixir_errors.print_diagnostic(diagnostic, read_snippet)
        warnings = [%{diagnostic | file: file && Path.absname(file)} | warnings]
        wait_for_messages(queue, spawned, waiting, files, result, warnings, errors, state)

      {:diagnostic, %{severity: :error} = diagnostic, read_snippet} ->
        errors = [{diagnostic, read_snippet} | errors]
        wait_for_messages(queue, spawned, waiting, files, result, warnings, errors, state)

      {:file_ok, child_pid, ref, file, lexical} ->
        state.each_file.(file, lexical)
        send(child_pid, ref)
        {file, spawned, files} = discard_file_pid(spawned, files, child_pid)
        file && Report.maybe_log_file_profile(file, state)
        # A worker that rescued UndefinedFunctionError may still be listed.
        waiting = Map.delete(waiting, child_pid)
        spawn_workers(queue, spawned, waiting, files, result, warnings, errors, state)

      {:file_cancel, child_pid} ->
        {_file, spawned, files} = discard_file_pid(spawned, files, child_pid)
        spawn_workers(queue, spawned, waiting, files, result, warnings, errors, state)

      {:file_error, child_pid, file, {kind, reason, stack}} ->
        {_file, _spawned, files} = discard_file_pid(spawned, files, child_pid)
        Report.terminate(files)

        Report.return_error(warnings, errors, state, fn ->
          Report.print_error(file, nil, kind, reason, stack)
          [Report.to_error(file, kind, reason, stack)]
        end)

      {:DOWN, ref, :process, pid, reason} when is_map_key(spawned, ref) ->
        # Async tasks have no file, so their reference is deleted here.
        spawned = Map.delete(spawned, ref)
        waiting = Map.delete(waiting, pid)
        {file, spawned, files} = discard_file_pid(spawned, files, pid)

        if file do
          Report.terminate(files)

          Report.return_error(warnings, errors, state, fn ->
            Report.print_error(file.file, nil, :exit, reason, [])
            [Report.to_error(file.file, :exit, reason, [])]
          end)
        else
          wait_for_messages(queue, spawned, waiting, files, result, warnings, errors, state)
        end
    end
  end

  defp discard_file_pid(spawned, files, pid) do
    case Enum.split_with(files, &(&1.pid == pid)) do
      {[file], files} ->
        Process.demonitor(file.ref, [:flush])
        {file, Map.delete(spawned, file.ref), files}

      {[], files} ->
        {nil, spawned, files}
    end
  end

  defp load_pending(kind, module, result, state) do
    case result do
      %{{:module, ^module} => {binary, load_status}}
      when kind in [:module, :struct] and is_binary(binary) ->
        case load_status do
          true ->
            {:found, result}

          false ->
            pid = load_module(module, binary, state.dest)
            {{:loading, pid}, Map.put(result, {:module, module}, {binary, pid})}

          pid when is_pid(pid) ->
            {{:loading, pid}, result}
        end

      _ ->
        {:found, result}
    end
  end

  # Modules load in a process of their own, so that the scheduler is not
  # blocked; the workers waiting on one monitor that process.
  defp load_module(module, binary, dest) do
    {pid, _ref} =
      :erlang.spawn_opt(
        fn ->
          beam_location =
            case dest do
              nil ->
                []

              dest ->
                :filename.join(
                  :elixir_utils.characters_to_list(dest),
                  Atom.to_charlist(module) ++ ~c".beam"
                )
            end

          :code.load_binary(module, beam_location, binary)
        end,
        monitor: [tag: {:module_loaded, module}]
      )

    pid
  end

  defp update_result(result, kind, module, value) do
    available =
      case Map.get(result, {kind, module}) do
        [_ | _] = pids -> Enum.map(pids, &{&1, :found})
        _ -> []
      end

    {available, Map.put(result, {kind, module}, value)}
  end
end
