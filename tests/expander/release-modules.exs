# Rebuild release-modules.tsv from the pinned Elixir and OTP applications.
# Loading the resource reads metadata without starting the application.
applications =
  for path <- :code.get_path(),
      file <- Path.wildcard("#{path}/*.app"),
      do: String.to_atom(Path.basename(file, ".app"))

names = fn atoms ->
  atoms |> Enum.map(&Atom.to_string/1) |> Enum.uniq() |> Enum.sort() |> Enum.join(",")
end

for app <- Enum.sort(Enum.uniq(applications)) do
  case Application.load(app) do
    :ok -> :ok
    {:error, {:already_loaded, ^app}} -> :ok
  end

  deps = Application.spec(app, :applications) ++ Application.spec(app, :included_applications)
  modules = Application.spec(app, :modules)
  modules = if app == :erts, do: modules ++ :erlang.pre_loaded(), else: modules
  if modules != [] or deps != [] do
    IO.puts("#{app}\t#{names.(deps)}\t#{names.(modules)}")
  end
end
