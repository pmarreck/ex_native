# SPDX-License-Identifier: Apache-2.0
# SPDX-FileCopyrightText: 2021 The Elixir Team
# SPDX-FileCopyrightText: 2012 Plataformatec
#
# Adapted by ExNative from Elixir's lib/elixir/lib/kernel/parallel_compiler.ex
# (pinned Elixir 1.20.5): what the scheduler reports, as Elixir's does: the
# time each file takes, long compilations, profiles, errors and deadlocks.

defmodule ExNative.Frontend.ParallelCompiler.Report do
  @moduledoc false

  ## Profiles

  def profile_init(:time), do: {:time, System.monotonic_time(), 0}
  def profile_init(nil), do: :none

  def profile(%{profile: :none}, _what, fun), do: fun.()

  def profile(%{profile: {:time, _, _}}, what, fun) do
    {time, result} = :timer.tc(fun)
    what = if is_binary(what), do: what, else: what.()
    IO.puts(:stderr, "[profile] Finished #{what} in #{div(time, 1000)}ms")
    result
  end

  def cycle_timing(_result, %{profile: :none} = state), do: state

  def cycle_timing(result, %{profile: {:time, cycle_start, module_counter}} = state) do
    modules = Enum.count(result, &match?({{:module, _}, {binary, _}} when is_binary(binary), &1))
    now = System.monotonic_time()
    time = System.convert_time_unit(now - cycle_start, :native, :millisecond)

    IO.puts(
      :stderr,
      "[profile] Finished compilation cycle of #{modules - module_counter} modules in #{time}ms"
    )

    %{state | profile: {:time, now, modules}}
  end

  ## Timing of each file

  def update_timing(files, pid, key) do
    Enum.map(files, fn data -> if data.pid == pid, do: update_timing(data, key), else: data end)
  end

  def update_timing(data, :compiling) do
    time = System.monotonic_time()
    %{data | compiling: data.compiling + time - data.timestamp, timestamp: time}
  end

  def update_timing(data, {:waiting, kind, on}) do
    time = System.monotonic_time()
    %{data | waiting: [{kind, on, time - data.timestamp} | data.waiting], timestamp: time}
  end

  def maybe_warn_long_compilation(data, state) do
    compiling = System.convert_time_unit(data.compiling, :native, :millisecond)

    if not data.warned and compiling >= state.long_compilation_threshold do
      if is_function(state.each_long_compilation, 2) do
        state.each_long_compilation.(data.file, data.pid)
      else
        state.each_long_compilation.(data.file)
      end

      %{data | warned: true}
    else
      data
    end
  end

  def maybe_log_file_profile(data, state) do
    data = data |> update_timing(:compiling) |> maybe_warn_long_compilation(state)

    if state.profile != :none do
      compiling = padded_ms(data.compiling)
      relative = Path.relative_to_cwd(data.file)

      messages =
        case List.pop_at(data.waiting, 0) do
          {nil, []} ->
            "[profile] #{compiling}ms compiling +      0ms waiting while compiling #{relative}"

          {{kind, on, time}, rest} ->
            first = [
              "[profile] #{compiling}ms compiling + ",
              waiting_message(time, kind, on, relative)
            ]

            details =
              Enum.map(rest, fn {kind, on, time} ->
                ["\n[profile]                    | ", waiting_message(time, kind, on, relative)]
              end)

            [first | details]
        end

      IO.puts(:stderr, messages)
    end
  end

  defp waiting_message(time, kind, on, relative),
    do: "#{padded_ms(time)}ms waiting for #{kind} #{inspect(on)} while compiling #{relative}"

  defp padded_ms(time) do
    time
    |> System.convert_time_unit(:native, :millisecond)
    |> Integer.to_string()
    |> String.pad_leading(6, " ")
  end

  ## Errors and deadlocks

  def return_error(warnings, errors, state, fun) do
    state.purge_compiler_modules.()

    errors =
      Enum.map(errors, fn {%{file: file} = diagnostic, read_snippet} ->
        :elixir_errors.print_diagnostic(diagnostic, read_snippet)
        %{diagnostic | file: file && Path.absname(file)}
      end)

    info = %{compile_warnings: Enum.reverse(warnings), runtime_warnings: []}
    {{:error, Enum.reverse(errors, fun.()), info}, state}
  end

  def handle_deadlock(waiting, files) do
    deadlock =
      for %{pid: pid, file: file} <- files do
        {:current_stacktrace, stacktrace} = Process.info(pid, :current_stacktrace)
        Process.exit(pid, :kill)
        %{kind: kind, on: on, position: position} = Map.fetch!(waiting, pid)
        description = "deadlocked waiting on #{kind} #{inspect(on)}"
        error = CompileError.exception(description: description, file: nil, line: nil)
        print_error(file, position, :error, error, stacktrace)
        {Path.relative_to_cwd(file), position, on, description, stacktrace}
      end

    IO.puts(:stderr, """

    Compilation failed because of a deadlock between files.
    The following files depended on the following modules:
    """)

    max = deadlock |> Enum.map(&(&1 |> elem(0) |> String.length())) |> Enum.max()

    for {file, _, module, _, _} <- deadlock do
      IO.puts(:stderr, ["  ", String.pad_leading(file, max), " => " | inspect(module)])
    end

    IO.puts(
      :stderr,
      "\nEnsure there are no compile-time dependencies between those files " <>
        "(such as structs or macros) and that the modules they reference exist " <>
        "and are correctly named\n"
    )

    for {file, position, _, description, stacktrace} <- deadlock do
      file = Path.absname(file)

      %{
        severity: :error,
        file: file,
        source: file,
        position: position,
        message: description,
        stacktrace: stacktrace,
        span: nil
      }
    end
  end

  def terminate(files) do
    for %{pid: pid} <- files, do: Process.exit(pid, :kill)

    for %{pid: pid} <- files do
      receive do
        {:DOWN, _, :process, ^pid, _} -> :ok
      end
    end

    :ok
  end

  def print_error(file, position, kind, reason, stack) do
    position = if is_integer(position), do: ":#{position}", else: ""

    IO.write(:stderr, [
      "\n== Compilation error in file #{Path.relative_to_cwd(file)}#{position} ==\n",
      Kernel.CLI.format_error(kind, reason, stack)
    ])
  end

  def to_error(source, kind, reason, stack) do
    {file, line, span} = snippet_info(source, reason, stack)
    source = Path.absname(source)

    %{
      file: file || source,
      source: source,
      position: line || 0,
      message: :unicode.characters_to_binary(Kernel.CLI.format_error(kind, reason, stack)),
      severity: :error,
      stacktrace: stack,
      span: span,
      details: {kind, reason}
    }
  end

  defp snippet_info(
         _file,
         %{file: file, line: line, column: column, end_line: end_line, end_column: end_column},
         _stack
       )
       when is_integer(line) and line > 0 and is_integer(column) and column >= 0 and
              is_integer(end_line) and end_line > 0 and is_integer(end_column) and end_column >= 0 do
    {Path.absname(file), {line, column}, {end_line, end_column}}
  end

  defp snippet_info(_file, %{file: file, line: line, column: column}, _stack)
       when is_integer(line) and line > 0 and is_integer(column) and column >= 0 do
    {Path.absname(file), {line, column}, nil}
  end

  defp snippet_info(_file, %{line: line}, _stack) when is_integer(line) and line > 0 do
    {nil, line, nil}
  end

  defp snippet_info(file, :undef, [{_, _, _, []}, {_, _, _, info} | _]) do
    snippet_from_stacktrace(info, file)
  end

  defp snippet_info(file, _reason, [{_, _, _, [file: expanding]}, {_, _, _, info} | _])
       when expanding in [~c"expanding macro", ~c"expanding struct"] do
    snippet_from_stacktrace(info, file)
  end

  defp snippet_info(file, _reason, [{_, _, _, info} | _]) do
    snippet_from_stacktrace(info, file)
  end

  defp snippet_info(_, _, _), do: {nil, nil, nil}

  defp snippet_from_stacktrace(info, file) do
    if Keyword.get(info, :file) == to_charlist(Path.relative_to_cwd(file)) do
      {nil, Keyword.get(info, :line), nil}
    else
      {nil, nil, nil}
    end
  end
end
