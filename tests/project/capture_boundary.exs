[frontend, project, entry, required, excluded] = System.argv()
Code.require_file("capture.exs", frontend)
Code.require_file("project.exs", frontend)

entry = if entry == "", do: nil, else: entry
{{:ok, %{modules: modules}}, _diagnostics} = ExNative.Frontend.Project.compile(project, entry)
names = Enum.map(Map.keys(modules), &Atom.to_string/1)
missing = String.split(required, ",") -- names
unexpected = Enum.filter(String.split(excluded, ","), &(&1 in names))

case {missing, unexpected} do
  {[], []} -> :ok
  _ -> raise "project capture missed #{inspect(missing)} and unexpectedly loaded #{inspect(unexpected)}"
end
