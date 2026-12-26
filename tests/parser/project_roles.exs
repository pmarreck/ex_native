# Pinned Elixir supplies two independent observations. The quoted forms
# tell us how each alias is used. Compiler traces tell us which module
# it names, including modules created by defimpl.
defmodule ProjectRoles do
  def run(manifest, root, records) do
    programs = File.stream!(manifest) |> Enum.map(&String.split/1)
    files = for [_, file, _, _] <- programs, uniq: true, do: file
    sources = Path.wildcard(Path.join(root, "**/*.{ex,exs}")) |> Enum.group_by(&Path.basename/1)

    events =
      File.stream!(records)
      |> Stream.map(&String.split(String.trim_trailing(&1), "\t"))
      |> Enum.group_by(&Enum.at(&1, 1))

    # The manifest names individual Nix store files. The parser oracle
    # uses paths relative to the tests tree. Require identical bytes and
    # a unique path even for common basenames such as fixture.ex.
    reports =
      Map.new(files, fn file ->
        bytes = File.read!(file)
        [_, basename] = String.split(Path.basename(file), "-", parts: 2)
        [path] = sources |> Map.fetch!(basename) |> Enum.filter(&(File.read!(&1) == bytes))
        key = Path.join("tests", Path.relative_to(path, root))
        trace = Map.fetch!(events, key)
        [["compiled", ^key, _]] = Enum.filter(trace, &(hd(&1) == "compiled"))
        {file, %{file: file, sites: sites(file, bytes, trace)}}
      end)

    rows =
      Map.new(programs, fn [name, file, _target, _entry] ->
        {name, Map.fetch!(reports, file)}
      end)

    true = map_size(rows) == length(programs) and map_size(rows) > 0
    IO.puts(JSON.encode!(rows))
  end

  defp sites(file, bytes, trace) do
    quoted =
      Code.string_to_quoted!(bytes,
        columns: true,
        token_metadata: true,
        file: file,
        emit_warnings: false
      )

    {_, roles} = Macro.prewalk(quoted, %{}, &classify/2)
    modules = for ["module", _, line, "0", name] <- trace, do: {String.to_integer(line), name}
    {modules, derived} = split_derived(quoted, modules, roles, file)

    refs =
      for ["alias", _, line, col, name] <- trace,
          do: {{String.to_integer(line), String.to_integer(col)}, name}

    # Remote events point to the called name or the percent sign,
    # while the source role points to the beginning of the alias.
    confirmations =
      for [kind, _, line, col, name] <- trace,
          kind in ["call", "struct"],
          into: MapSet.new(),
          do: {kind, {String.to_integer(line), String.to_integer(col)}, name}

    raw = for {pos, {:directive, spelling}} <- roles, do: {pos, spelling}

    definitions =
      for {{line, col}, :definition} <- roles,
          {at, name} <- modules,
          line == at,
          do: [line, col, name, :definition]

    aliases =
      for {{line, col} = pos, name} <- refs ++ raw do
        role =
          case Map.fetch!(roles, pos) do
            {:directive, _} ->
              :directive

            {kind, site} when kind in [:call, :struct] ->
              if not MapSet.member?(confirmations, {Atom.to_string(kind), site, name}) do
                raise "missing #{kind} event for #{name} at #{file} #{inspect(site)}"
              end

              kind

            other when other in [:behaviour, :use, :name, :value] ->
              other
          end

        [line, col, name, role]
      end

    # A directive binding and aliases in a quoted template have no
    # compiler reference. Escaped expressions still run at this stage.
    reported =
      for [line, col, _, _] <- definitions ++ aliases, into: MapSet.new(), do: {line, col}

    expected =
      for {pos, role} <- roles, role not in [:binding, :template], into: MapSet.new(), do: pos

    if reported != expected or length(definitions) != length(modules) or
         length(aliases) != length(Enum.uniq(aliases)) do
      raise "unmatched source positions or traces for #{file}"
    end

    Enum.sort(derived ++ definitions ++ aliases)
  end

  # `@derive Inspect` defines a module the source does not name, at the
  # line of the struct. The traced modules without a definition in the
  # source must be exactly those, each once. Returns the other modules, and
  # the derived ones as definitions at the struct.
  def split_derived(quoted, modules, roles, file) do
    named = for {{line, _}, :definition} <- roles, into: MapSet.new(), do: line
    actual = for {line, _} = module <- modules, line not in named, do: module
    sites = derived(quoted, nil)
    expected = for [line, _, module, _] <- sites, do: {line, module}

    if Enum.sort(actual) != Enum.sort(expected) do
      raise "expected derived modules #{inspect(expected)} but traced #{inspect(actual)} in #{file}"
    end

    {modules -- actual, sites}
  end

  # A definition at the struct, for each derive of Inspect that a module
  # sets before it.
  defp derived({:defmodule, _, [{:__aliases__, _, name}, [{:do, body}]]}, owner) do
    owner = Module.concat(List.wrap(owner) ++ name)
    forms = with {:__block__, _, forms} <- body, do: forms

    {_, found} =
      Enum.reduce(List.wrap(forms), {0, []}, fn
        {:@, _, [{:derive, _, [protocols]}]}, {pending, found} ->
          {pending + Enum.count(List.wrap(protocols), &inspect?/1), found}

        {name, meta, [_]}, {pending, found} when name in [:defstruct, :defexception] ->
          module = Atom.to_string(Module.concat(Inspect, owner))
          {0, List.duplicate([meta[:line], meta[:column], module, :definition], pending) ++ found}

        form, {pending, found} ->
          {pending, derived(form, owner) ++ found}
      end)

    found
  end

  defp derived({:__block__, _, forms}, owner), do: Enum.flat_map(forms, &derived(&1, owner))
  defp derived(_form, _owner), do: []

  defp inspect?({protocol, _options}), do: inspect?(protocol)
  defp inspect?(protocol), do: match?({:__aliases__, _, [:Inspect]}, protocol)

  # The rule must reject every other set of modules.
  def check_derived do
    source = """
    defmodule A do
      @derive {Inspect, only: []}
      defstruct [:a]
      defmodule B do
        @derive [Inspect]
        defexception [:b]
      end
    end
    defimpl Inspect, for: C do
    end
    """

    quoted = Code.string_to_quoted!(source, columns: true, token_metadata: true)
    {_, roles} = Macro.prewalk(quoted, %{}, &classify/2)
    named = [{1, "Elixir.A"}, {4, "Elixir.A.B"}, {9, "Elixir.Inspect.C"}]
    [first, second] = [{3, "Elixir.Inspect.A"}, {6, "Elixir.Inspect.A.B"}]
    {^named, sites} = split_derived(quoted, named ++ [second, first], roles, "control")

    [[3, 3, "Elixir.Inspect.A", :definition], [6, 5, "Elixir.Inspect.A.B", :definition]] =
      Enum.sort(sites)

    for wrong <- [
          [],
          [first],
          [first, first],
          [first, first, second],
          [{6, "Elixir.Inspect.A"}, {3, "Elixir.Inspect.A.B"}],
          [first, {6, "Elixir.Inspect.B"}],
          [first, second, {7, "Elixir.Other"}]
        ] do
      accepted =
        try do
          split_derived(quoted, named ++ wrong, roles, "control")
        rescue
          RuntimeError -> nil
        end

      if accepted, do: raise("accepted derived modules #{inspect(wrong)}")
    end
  end

  defp loc(meta), do: {Keyword.fetch!(meta, :line), Keyword.fetch!(meta, :column)}
  defp put(result, {:__aliases__, meta, _}, label), do: Map.put(result, loc(meta), label)
  defp put(result, _, _), do: result

  defp classify({:quote, _, args}, result) do
    {_, result} = Macro.prewalk(args, result, fn form, r -> {form, put(r, form, :template)} end)

    {_, result} =
      Macro.prewalk(args, result, fn
        {kind, _, items}, r when kind in [:unquote, :unquote_splicing] ->
          {_, escaped} = Macro.prewalk(items, %{}, &classify/2)
          {nil, Map.merge(r, escaped)}

        other, r ->
          {other, r}
      end)

    {nil, result}
  end

  defp classify({name, _, [mod | args]} = node, result)
       when name in [:alias, :require, :import] do
    result = put(result, mod, {:directive, "Elixir." <> Macro.to_string(mod)})

    result =
      case args do
        [opts] when is_list(opts) -> put(result, Keyword.get(opts, :as), :binding)
        _ -> result
      end

    {node, result}
  end

  defp classify({name, meta, [mod | _]} = node, result) when name in [:defprotocol, :defmodule] do
    result =
      if is_atom(mod),
        do: Map.put(result, loc(meta), :definition),
        else: put(result, mod, :definition)

    {node, result}
  end

  defp classify({:defimpl, meta, [mod | _]} = node, result) do
    {node, result |> Map.put(loc(meta), :definition) |> put(mod, :behaviour)}
  end

  defp classify({:@, _, [{:behaviour, _, [mod]}]} = node, result),
    do: {node, put(result, mod, :behaviour)}

  defp classify({:use, _, [mod | _]} = node, result), do: {node, put(result, mod, :use)}

  defp classify({:%, meta, [mod, _]} = node, result),
    do: {node, put(result, mod, {:struct, loc(meta)})}

  defp classify({{:., _, [mod, _]}, meta, _} = node, result),
    do: {node, put(result, mod, {:call, loc(meta)})}

  defp classify({key, mod} = node, result) when key in [:name, :id],
    do: {node, put(result, mod, :name)}

  defp classify({:__aliases__, meta, _} = node, result),
    do: {node, Map.put_new(result, loc(meta), :value)}

  defp classify(node, result), do: {node, result}
end

[manifest, root, records] = System.argv()
ProjectRoles.check_derived()
ProjectRoles.run(manifest, root, records)
