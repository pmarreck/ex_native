# A struct with a requested name compares its tag to that atom.
# Exceptions additionally require the presence of the exception key.

defmacro is_struct(term, name) do
  named_struct(context(__CALLER__), term, name, false)
end

defmacro is_exception(term, name) do
  named_struct(context(__CALLER__), term, name, true)
end

defmacro is_exception(term) do
  case context(__CALLER__) do
    :guard ->
      unary = [context: Kernel, imports: [{1, Kernel}]]
      map = {:is_map, unary, [term]}
      tag = remote(:erlang, :map_get, [:__struct__, term])
      structure = guard_and(guard_and(map, key?(term, :__struct__)), {:is_atom, unary, [tag]})
      guard_and(structure, key?(term, :__exception__))

    nil ->
      map = {:%{}, [], [__exception__: anything()]}
      struct = {:%, [], [anything(), map]}
      {:case, [], [term, [do: [clause(struct, true), clause(anything(), false)]]]}

    other ->
      unverified({:is_exception, other})
  end
end

defp key?(term, key), do: remote(:erlang, :is_map_key, [key, term])

defp guard_and(left, right) do
  {:and, [context: Kernel, imports: [{2, Kernel}]], [left, right]}
end

defp named_struct(:guard, term, name, exception) do
  unary = [context: Kernel, imports: [{1, Kernel}]]
  binary = [context: Kernel, imports: [{2, Kernel}]]
  atom = {:or, binary, [{:is_atom, unary, [name]}, :fail]}
  map = guard_and({:is_map, unary, [term]}, atom)
  tag = remote(:erlang, :map_get, [:__struct__, term])
  matches = {:==, binary, [tag, name]}
  structure = guard_and(guard_and(map, key?(term, :__struct__)), matches)

  case exception do
    true -> guard_and(structure, key?(term, :__exception__))
    false -> structure
  end
end

defp named_struct(nil, term, name, exception) do
  meta = case exception do
    true -> []
    false -> [generated: true]
  end
  variable = {:name, meta, Kernel}
  wild = {:_, meta, Kernel}
  tag = {:__struct__, {:^, meta, [variable]}}
  fields = case exception do
    true -> [tag, {:__exception__, wild}]
    false -> [tag]
  end

  present = {:->, meta, [[{:%{}, meta, fields}], true]}
  absent = {:->, meta, [[wild], false]}
  check = {:case, meta, [term, [do: [present, absent]]]}
  unary = :lists.append(meta, [context: Kernel, imports: [{1, Kernel}]])
  guard = {:when, meta, [variable, {:is_atom, unary, [variable]}]}
  ok = {:->, meta, [[guard], check]}
  raise_meta = :lists.append(meta, [context: Kernel, imports: [{1, Kernel}, {2, Kernel}]])
  error = {:->, meta, [[wild], {:raise, raise_meta, [ArgumentError]}]}
  {:case, meta, [name, [do: [ok, error]]]}
end
