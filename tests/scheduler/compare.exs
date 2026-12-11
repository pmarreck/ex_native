# Compares the beams the project scheduler oracle (oracle.sh) lists as not
# the same byte for byte across its three builds: two with Elixir's
# scheduler (ELIXIR, AGAIN) and one with the frontend's (OURS). Wherever
# Elixir's two builds agree on a chunk, the frontend's build must agree
# with them: the same bytes, or for the debug info (Dbgi) the same term in
# the form described below, or for the checker chunk (ExCk) types that
# agree (see below). A chunk on which Elixir's own two builds differ says
# nothing about the frontend's scheduler: it is printed with the first
# place it differs, and counted. For a chunk that does not agree it prints
# the beam, the chunk and the first place it differs, and it exits with
# status 1.
#
# Each canonical form below answers a difference between two builds with
# Elixir's own scheduler. The VM creates the atoms of the modules it loads
# as it starts in an order that differs from one start to the next, even
# with one scheduler online (the code server loads modules for several
# processes, and their files finish reading in no fixed order), and a map
# orders its atom keys by when each was created. atoms.exs fixes the order
# of the atoms compiling creates, but not of these.
#
# Usage: elixir compare.exs ELIXIR AGAIN OURS LIST
[elixir_dir, again_dir, ours_dir, list] = System.argv()

# Applies fun to each element of a list, proper or improper.
map_list = fn
  map_list, [h | t], fun -> [fun.(h) | map_list.(map_list, t, fun)]
  _map_list, [], _fun -> []
  _map_list, tail, fun -> fun.(tail)
end

# Applies fun to each child of a term: the elements of a list or tuple,
# the values of a map (visited in the order of their keys). Maps go
# through :maps, since a struct's own protocols would enumerate a Range or
# a MapSet instead of its fields.
children = fn
  term, fun when is_list(term) ->
    map_list.(map_list, term, fun)

  term, fun when is_tuple(term) ->
    term |> Tuple.to_list() |> Enum.map(fun) |> List.to_tuple()

  term, fun when is_map(term) ->
    term
    |> :maps.to_list()
    |> Enum.sort()
    |> Enum.map(fn {k, v} -> {k, fun.(v)} end)
    |> :maps.from_list()

  term, _fun ->
    term
end

# A term with every :counter in its metadata set to 0, to decide orders by.
erase = fn
  _erase, {:counter, n} when is_integer(n) -> {:counter, 0}
  erase, term -> children.(term, &erase.(erase, &1))
end

# The pairs of each map literal in a term, {:%{}, meta, pairs}, in order.
# A struct's fields come from its __struct__/0 map, and a macro may build
# a literal from a map's entries, so the pairs come in the order of their
# atom keys: ExNativePhoenix.Counters expands %Ecto.Query{} with :sources
# before :prefix in one build and after it in another.
ordered = fn
  ordered, {:%{}, meta, pairs} when is_list(pairs) ->
    pairs = Enum.map(pairs, &ordered.(ordered, &1))

    if Enum.all?(pairs, &match?({_, _}, &1)),
      do: {:%{}, meta, Enum.sort_by(pairs, &erase.(erase, &1))},
      else: {:%{}, meta, pairs}

  ordered, term ->
    children.(term, &ordered.(ordered, &1))
end

# Numbers each :counter in order of first appearance. Quoting and macro
# expansion number variables with :erlang.unique_integer/0 where no module
# is being compiled, whose values depend on the order of calls across
# parallel workers (Ecto.Association.BelongsTo differs there between
# builds); the same counter still gets the same number.
renumber = fn
  _renumber, {:counter, n} when is_integer(n) ->
    seen = Process.get(:exnative_counters, %{})
    index = Map.get(seen, n, map_size(seen))
    Process.put(:exnative_counters, Map.put(seen, n, index))
    {:counter, index}

  renumber, term ->
    children.(term, &renumber.(renumber, &1))
end

# The debug info decoded, with the clauses of each definition in order: a
# macro that defines clauses from a map's entries defines them in the
# map's order (Postgrex.ErrorCode, from Enum.group_by/2 over atom keys).
# Then map literals in order and counters numbered. The Code chunk,
# compared byte for byte, still shows a change of order that changes what
# runs.
debug_info = fn bytes ->
  term =
    case :erlang.binary_to_term(bytes) do
      {:debug_info_v1, backend, {:elixir_v1, %{definitions: definitions} = map, specs}} ->
        sorted =
          for {name, kind, meta, clauses} <- definitions,
              do: {name, kind, meta, Enum.sort_by(clauses, &erase.(erase, &1))}

        {:debug_info_v1, backend, {:elixir_v1, %{map | definitions: sorted}, specs}}

      # An Erlang module's abstract code, as rebar3 or Mix compiles it.
      other ->
        other
    end

  Process.put(:exnative_counters, %{})
  renumber.(renumber, ordered.(ordered, term))
end

# Each chunk in the form compared: the debug info as above, the checker
# chunk decoded, any other chunk as its bytes.
form = fn
  _id, nil -> nil
  ~c"Dbgi", bytes -> debug_info.(bytes)
  ~c"ExCk", bytes -> :erlang.binary_to_term(bytes)
  _id, bytes -> bytes
end

# Whether two checker chunks agree: the same term, except that where both
# hold a type, one may be a subtype of the other. Elixir infers a more
# precise type when a struct it uses was compiled first, so its own builds
# differ there, in two states that two builds can share by chance: of two
# builds of the Phoenix acceptance application with Elixir's scheduler, one
# gave DBConnection.Query.Postgrex.TextQuery.encode/3 the argument
# %{__struct__: Postgrex.TextQuery, statement: term()} and the other
# %{..., __struct__: Postgrex.TextQuery}. A type is a map over the keys of
# Module.Types.Descr; others are compared as terms.
type_keys = [:bitmap, :atom, :tuple, :map, :list, :fun, :optional, :dynamic]
type? = fn term -> is_map(term) and Enum.all?(:maps.keys(term), &(&1 in type_keys)) end
same_keys? = fn x, y -> Enum.sort(:maps.keys(x)) == Enum.sort(:maps.keys(y)) end

agree = fn agree, x, y ->
  cond do
    x == y ->
      true

    type?.(x) and type?.(y) ->
      Module.Types.Descr.subtype?(x, y) or Module.Types.Descr.subtype?(y, x)

    is_list(x) and is_list(y) and length(x) == length(y) ->
      Enum.zip(x, y) |> Enum.all?(fn {p, q} -> agree.(agree, p, q) end)

    is_tuple(x) and is_tuple(y) and tuple_size(x) == tuple_size(y) ->
      agree.(agree, Tuple.to_list(x), Tuple.to_list(y))

    is_map(x) and is_map(y) and same_keys?.(x, y) ->
      Enum.all?(:maps.keys(x), &agree.(agree, :maps.get(&1, x), :maps.get(&1, y)))

    true ->
      false
  end
end

# The first place two terms differ: the path of positions and keys to it
# and the two subterms there.
first = fn first, x, y, path ->
  cond do
    x == y ->
      nil

    is_list(x) and is_list(y) and length(x) == length(y) ->
      Enum.zip(x, y)
      |> Enum.with_index()
      |> Enum.find_value(fn {{p, q}, i} -> first.(first, p, q, [i | path]) end)

    is_tuple(x) and is_tuple(y) and tuple_size(x) == tuple_size(y) ->
      first.(first, Tuple.to_list(x), Tuple.to_list(y), path)

    is_map(x) and is_map(y) and same_keys?.(x, y) ->
      x
      |> :maps.keys()
      |> Enum.sort()
      |> Enum.find_value(&first.(first, :maps.get(&1, x), :maps.get(&1, y), [&1 | path]))

    true ->
      {Enum.reverse(path), x, y}
  end
end

# Prints the sizes of two forms of a chunk, or for decoded terms the first
# place they differ.
explain = fn
  x, y, _left, _right when is_binary(x) and is_binary(y) ->
    IO.puts("  #{byte_size(x)} and #{byte_size(y)} bytes")

  x, y, left, right when x != nil and y != nil ->
    {path, p, q} = first.(first, x, y, [])
    IO.puts("  first at #{inspect(path)}:")
    IO.puts("    #{left}: " <> inspect(p, limit: 200, printable_limit: 500))
    IO.puts("    #{right} " <> inspect(q, limit: 200, printable_limit: 500))

  _x, _y, _left, _right ->
    IO.puts("  present in only one")
end

chunks = fn dir, beam ->
  {:ok, _, chunks} = :beam_lib.all_chunks(String.to_charlist(Path.join(dir, beam)))
  Map.new(chunks)
end

results =
  for beam <- String.split(File.read!(list), "\n", trim: true) do
    a = chunks.(elixir_dir, beam)
    b = chunks.(again_dir, beam)
    o = chunks.(ours_dir, beam)

    for id <- Enum.sort(Enum.uniq(Map.keys(a) ++ Map.keys(b) ++ Map.keys(o))) do
      {fa, fb, fo} = {form.(id, a[id]), form.(id, b[id]), form.(id, o[id])}

      cond do
        fa != fb ->
          IO.puts("#{beam}: chunk #{id} differs between Elixir's own two builds")
          explain.(fa, fb, "Elixir's", "again:   ")
          {:varies, id}

        fo == fa or (id == ~c"ExCk" and fa != nil and fo != nil and agree.(agree, fo, fa)) ->
          :same

        true ->
          IO.puts(
            "#{beam}: chunk #{id} differs from Elixir's, on which Elixir's two builds agree"
          )

          explain.(fa, fo, "Elixir's", "ours:    ")
          :differs
      end
    end
  end
  |> List.flatten()

varies = for {:varies, id} <- results, do: List.to_string(id)

summary =
  varies
  |> Enum.frequencies()
  |> Enum.sort()
  |> Enum.map_join(", ", fn {id, n} -> "#{id} #{n}" end)

IO.puts("varies #{length(varies)} #{summary}")
if :differs in results, do: System.halt(1)
