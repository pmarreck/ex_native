defmodule ExNative.Frontend.Erlang.Patterns do
  @moduledoc false
  # Variables, patterns, binary segment specifications, and guards for the
  # Erlang translator. Map keys, binary sizes, and guard operands refer to
  # values, which env.expr translates.

  import ExNative.Frontend.Erlang.Shapes
  import ExNative.Frontend.Erlang.Ast

  @version {ExNative.Frontend.Erlang, :version}

  # Versions are unique within one definition, including the helpers that
  # its letrec functions become.
  def start_definition, do: Process.put(@version, 0)
  def finish_module, do: Process.delete(@version)

  def bind(env, var) do
    name = :cerl.var_name(var)
    ast = fresh(name)
    env = Map.update(env, :records, %{}, &Map.delete(&1, name))
    {%{env | vars: Map.put(env.vars, name, ast)}, ast}
  end

  # The record tag and size a variable is known to match, from an alias
  # pattern such as #state{} = State.
  def known_record(env, var), do: Map.get(Map.get(env, :records, %{}), :cerl.var_name(var))

  defp remember_record(env, var, pattern) do
    with :tuple <- :cerl.type(pattern),
         [tag | _] = fields <- :cerl.tuple_es(pattern),
         :literal <- :cerl.type(tag),
         tag when is_atom(tag) <- :cerl.concrete(tag) do
      Map.update(env, :records, %{:cerl.var_name(var) => {tag, length(fields)}}, &Map.put(&1, :cerl.var_name(var), {tag, length(fields)}))
    else
      _ -> env
    end
  end

  def fresh(name) do
    version = Process.get(@version) + 1
    Process.put(@version, version)
    {:"v#{version}_#{identifier_text(to_string(name))}", [version: version], nil}
  end

  # Each byte outside [A-Za-z0-9_] becomes an underscore, so a character of
  # several bytes becomes several, as a regular expression without the
  # unicode flag gave; this is cheaper than running one per variable.
  defp identifier_text(text) do
    for <<byte <- text>>, into: "" do
      if byte in ?A..?Z or byte in ?a..?z or byte in ?0..?9 or byte == ?_, do: <<byte>>, else: "_"
    end
  end

  def lookup(env, var) do
    name = :cerl.var_name(var)

    case env.vars do
      %{^name => ast} -> ast
      _ -> raise ArgumentError, "unbound Core Erlang variable #{inspect(name)}"
    end
  end

  def patterns(nodes, env) do
    {asts, env} =
      Enum.map_reduce(nodes, env, fn node, env ->
        {env, ast} = pattern(node, env)
        {ast, env}
      end)

    {env, asts}
  end

  defp pattern(node, env) do
    case :cerl.type(node) do
      :var ->
        bind(env, node)

      :literal ->
        {env, Macro.escape(:cerl.concrete(node))}

      :alias ->
        {env, pattern} = pattern(:cerl.alias_pat(node), env)
        {env, var} = bind(env, :cerl.alias_var(node))
        {remember_record(env, :cerl.alias_var(node), :cerl.alias_pat(node)), {:=, [], [pattern, var]}}

      :cons ->
        {env, [head, tail]} = patterns([:cerl.cons_hd(node), :cerl.cons_tl(node)], env)
        {env, cons(head, tail)}

      :tuple ->
        {env, items} = patterns(:cerl.tuple_es(node), env)
        {env, tuple(items)}

      :values ->
        {env, items} = patterns(:cerl.values_es(node), env)
        {env, values(items)}

      :map ->
        {env, pairs} =
          Enum.reduce(:cerl.map_es(node), {env, []}, fn pair, {env, pairs} ->
            # A key may name a bound variable, which Elixir matches pinned.
            key =
              Macro.postwalk(bound_value(:cerl.map_pair_key(pair), env), fn
                {name, meta, nil} = var when is_atom(name) -> {:^, meta, [var]}
                other -> other
              end)

            {env, value} = pattern(:cerl.map_pair_val(pair), env)
            {env, [{key, value} | pairs]}
          end)

        {env, {:%{}, [], Enum.reverse(pairs)}}

      :binary ->
        {env, segments} =
          Enum.reduce(:cerl.binary_segments(node), {env, []}, fn segment, {env, segments} ->
            {env, value} = pattern(:cerl.bitstr_val(segment), env)
            {env, [{:"::", [], [value, segment_spec(segment, env)]} | segments]}
          end)

        {env, {:<<>>, [], Enum.reverse(segments)}}

      other ->
        raise ArgumentError, "unsupported Core Erlang pattern #{other}"
    end
  end

  defp bound_value(node, env) do
    {ast, _state} = env.expr.(node, env, %{helpers: [], counter: 0})
    ast
  end

  @default_units %{integer: 1, float: 1, binary: 8}

  def segment_spec(segment, env) do
    type = :cerl.concrete(:cerl.bitstr_type(segment))
    unit = :cerl.concrete(:cerl.bitstr_unit(segment))
    size = :cerl.bitstr_size(segment)

    size =
      if :cerl.type(size) == :literal and :cerl.concrete(size) in [:all, :undefined],
        do: [],
        else: [{:size, [], [bound_value(size, env)]}]

    unit = if Map.has_key?(@default_units, type) and unit != @default_units[type], do: [{:unit, [], [unit]}], else: []

    flags =
      for flag <- :cerl.concrete(:cerl.bitstr_flags(segment)), flag in [:signed, :little, :native], do: {flag, [], nil}

    Enum.reduce(size ++ unit ++ flags, {type, [], nil}, fn part, spec -> {:-, [], [spec, part]} end)
  end

  def guard(node, env, state) do
    if :cerl.is_c_atom(node) and :cerl.atom_val(node) == true do
      {[], state}
    else
      {ast, state} = guard_expr(node, env, state)
      {[ast], state}
    end
  end

  # Guards inline their let bindings and use the short-circuit operators.
  defp guard_expr(node, env, state) do
    case :cerl.type(node) do
      :let ->
        [var] = :cerl.let_vars(node)
        {value, state} = guard_expr(:cerl.let_arg(node), env, state)
        guard_expr(:cerl.let_body(node), %{env | vars: Map.put(env.vars, :cerl.var_name(var), value)}, state)

      :call ->
        module = :cerl.atom_val(:cerl.call_module(node))
        name = :cerl.atom_val(:cerl.call_name(node))
        {args, state} = Enum.map_reduce(:cerl.call_args(node), state, &guard_expr(&1, env, &2))
        {guard_call(module, name, args), state}

      # A guard that raises fails, which Elixir guards do as well.
      :try ->
        guard_expr(:cerl.try_arg(node), env, state)

      :case ->
        case short_circuit(node) do
          {operator, left, right} ->
            {[left, right], state} = Enum.map_reduce([left, right], state, &guard_expr(&1, env, &2))
            {erlang(operator, [left, right]), state}

          nil ->
            raise ArgumentError, "unsupported case expression in a guard"
        end

      _ ->
        env.expr.(node, env, state)
    end
  end

  defp guard_call(:erlang, :and, args), do: erlang(:andalso, args)
  defp guard_call(:erlang, :or, args), do: erlang(:orelse, args)

  defp guard_call(:erlang, :is_record, [value, tag, size]),
    do: record_guard(value, tag, erlang(:"=:=", [erlang(:tuple_size, [value]), size]))

  defp guard_call(:erlang, :is_record, [value, tag]),
    do: record_guard(value, tag, erlang(:>, [erlang(:tuple_size, [value]), 0]))

  defp guard_call(module, name, args), do: remote(module, name, args)
end
