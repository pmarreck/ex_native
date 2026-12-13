# The analysis runs in this process, whose heap grows to tens of millions
# of words. From the default heap it collected it in hundreds of full
# sweeps, and when they came depended on timing: one project check's step
# counted 46 or 60 billion instructions from run to run. Starting at 16
# million words (128 MB), it counted 38.3 to 38.7 billion and a small
# program's check slightly less than before (docs/plan_context/
# work-budgets.md).
Process.flag(:min_heap_size, 16_777_216)

# The process also collects when the binaries it refers to outgrow its
# binary heap, whose size the VM adjusts at each collection. Reading the
# stored standard library, how far that heap had grown when a collection
# came varied from run to run, and with it which collections followed:
# application-concurrent's emit counted 72 or 85 billion instructions.
# Starting it at 16 million words, the size of the heap above, the emit
# counted 71.1 to 71.3 billion in 12 runs (docs/plan_context/
# work-budgets.md).
Process.flag(:min_bin_vheap_size, 16_777_216)

[source, frame | entry] = System.argv()
if File.dir?(source) do
  Code.require_file("project.exs", __DIR__)
else
  Code.require_file("stdlib.exs", __DIR__)
end
ExNative.Frontend.Exchange.write(source, frame, List.first(entry))

# The compiler asks for the reductions this VM executed, the BEAM's count of
# work done, when a check budgets its work (crates/exnative-cli/src/work_report.rs),
# without those the VM's dirty process signal handlers spent waiting (work.exs).
case System.get_env("EXN_FRONTEND_WORK") do
  nil ->
    :ok

  path ->
    Code.require_file("work.exs", __DIR__)
    File.write!(path, "#{ExNative.Frontend.Work.reductions()}\n")
end
