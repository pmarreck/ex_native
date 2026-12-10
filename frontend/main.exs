[source, frame | entry] = System.argv()
if File.dir?(source) do
  Code.require_file("project.exs", __DIR__)
else
  Code.require_file("stdlib.exs", __DIR__)
end
ExNative.Frontend.Exchange.write(source, frame, List.first(entry))

# The compiler asks for the reductions this VM executed, the BEAM's count of
# work done, when a check budgets its work (crates/exnative-cli/src/work_report.rs).
case System.get_env("EXN_FRONTEND_WORK") do
  nil ->
    :ok

  path ->
    {reductions, _} = :erlang.statistics(:exact_reductions)
    File.write!(path, "#{reductions}\n")
end
