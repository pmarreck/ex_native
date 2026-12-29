# Rebuild the optional application resources without starting any of them.
# Preserve order, including duplicate entries if an upstream resource has any.
names = fn atoms ->
  Enum.map_join(atoms, ",", fn atom ->
    name = Atom.to_string(atom)
    false = String.contains?(name, [",", "\t", "\n", "\r"])
    name
  end)
end

for app <- [:asn1, :crypto, :eex, :public_key, :runtime_tools, :ssl, :xmerl] do
  path = :code.where_is_file(~c"#{app}.app")
  {:ok, [{:application, ^app, fields}]} = :file.consult(path)
  [] = Keyword.drop(fields, [:vsn, :description, :registered, :applications, :modules,
                             :runtime_dependencies, :optional_applications, :mod, :env])
  [] = Keyword.get(fields, :optional_applications, [])
  # These fields require native behavior. A change must be reviewed,
  # even if someone regenerates the table during an OTP upgrade.
  callback = case app do
    :runtime_tools -> {:runtime_tools, []}
    :ssl -> {:ssl_app, []}
    _ -> []
  end
  ^callback = Keyword.get(fields, :mod, [])
  defaults = if app == :crypto, do: [fips_mode: false, rand_cache_size: 896], else: []
  ^defaults = Enum.sort(Keyword.get(fields, :env, []))
  row = [
    app, Keyword.fetch!(fields, :vsn), Keyword.fetch!(fields, :description),
    names.(Keyword.fetch!(fields, :applications)), names.(Keyword.fetch!(fields, :registered)),
    names.(Keyword.fetch!(fields, :modules))
  ]
  false = Enum.any?(row, &String.contains?(to_string(&1), ["\t", "\n", "\r"]))
  IO.puts(Enum.join(row, "\t"))
end
