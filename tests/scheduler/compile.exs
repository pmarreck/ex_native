# One build of the project scheduler oracle (oracle.sh): compiles the Mix
# project in PROJECT from clean, with Elixir's scheduler, or with the
# frontend's (frontend/parallel_compiler.exs) when MODE is "ours", and
# writes Mix's status and diagnostics to OUT, one per line, sorted. The
# frontend's build is captured for its macro evidence, which
# macro_evidence.exs compares, printing "macro evidence MODULES MEASURED".
#
# Usage: elixir compile.exs MODE PROJECT FRONTEND ATOMS OUT
# ATOMS is a file atoms.exs wrote, whose atoms are created first, or "-".
[mode, project, frontend, atoms, out] = System.argv()

# The atoms the project's beams hold, created now, in order, before Mix
# compiles anything (atoms.exs says why).
if atoms != "-" do
  atoms |> File.read!() |> :erlang.binary_to_term() |> Enum.each(&String.to_atom/1)
end

Mix.start()
# As the mix command does: archives such as Hex, whose SCM fetched
# dependencies need, and MIX_PATH.
Mix.Local.append_archives()
Mix.Local.append_paths()

if mode == "ours" do
  Code.require_file(Path.join(frontend, "parallel_compiler.exs"))
  Code.require_file(Path.join(__DIR__, "macro_evidence.exs"))
  ExNative.Frontend.ParallelCompiler.install()
end

build = fn ->
  Mix.Project.in_project(:exnative_scheduler_oracle, project, fn _ ->
    # The project's configuration, which the mix command loads before
    # running any task: code may read it as it compiles (a module of one
    # Phoenix application raises in its body unless a mailer is
    # configured).
    Mix.Task.run("loadconfig")
    # The dependencies first, as mix deps.compile builds them (Mix
    # dependencies through the same scheduler), then the root project
    # without the lock check, which asks git about git dependencies, and
    # these come without git or their .git directories.
    Mix.Task.run("deps.compile")
    Mix.Task.run("compile", ["--no-deps-check", "--return-errors", "--no-listeners"])
  end)
end

# The frontend's build is captured, as the frontend captures a project's
# compile, for the macro evidence that macro_evidence.exs compares.
{{status, diagnostics}, trace} =
  if mode == "ours",
    do: ExNative.Frontend.OriginalMacroEvidence.capture(build),
    else: {build.(), nil}

# The build used the scheduler it was meant to.
scheduler =
  Kernel.ParallelCompiler.module_info(:exports) |> Keyword.has_key?(:__exnative_scheduler__)

true = scheduler == (mode == "ours")

lines =
  for diagnostic <- diagnostics do
    file = diagnostic.file && Path.relative_to(diagnostic.file, project)

    inspect(
      {diagnostic.severity, diagnostic.compiler_name, file, diagnostic.position,
       diagnostic.message}
    )
  end

File.write!(out, Enum.map_join(["status #{status}" | Enum.sort(lines)], &[&1, ?\n]))

# The modules whose evidence was compared, and how many were measured,
# for oracle.sh to count.
if mode == "ours" do
  {modules, measured} = SchedulerOracle.MacroEvidence.check(trace, System.fetch_env!("MIX_BUILD_PATH"))
  IO.puts("macro evidence #{modules} #{measured}")
end
