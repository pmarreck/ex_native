Code.require_file("erlang_shapes.exs", __DIR__)
Code.require_file("erlang_patterns.exs", __DIR__)

defmodule ExNative.Frontend.Erlang do
  @moduledoc false
  # Translates an Erlang module into the expanded Elixir definition format
  # the rest of the frontend consumes. The pinned OTP compiler lowers the
  # module to Core Erlang first, so records, macros, and comprehensions are
  # already expanded, patterns are linear, and variables exported from case
  # branches are explicit value lists.
  #
  # Each definition is {{name, arity}, :def | :defp, meta, clauses}, and
  # each clause is {meta, args, guards, body}. Variables carry a :version
  # unique within their definition. Functions bound by letrec become private
  # helper definitions that take the variables they capture as leading
  # parameters. Local calls carry erlang_local: true in their metadata,
  # because an Erlang function may be named like an Elixir special form.
  # Functions the runtime implements natively (NIF stubs) are listed in
  # :natives, and calls to them stay remote calls.

  import ExNative.Frontend.Erlang.Shapes
  import ExNative.Frontend.Erlang.Ast
  import ExNative.Frontend.Erlang.Patterns

  # The Nix build stores this translator's result for the OTP modules
  # programs reach most (nix/translate-otp.exs) in otp/ beside the
  # frontend. A stored result stands only for the module it was made from:
  # same name, same MD5.
  @stored Path.join(__DIR__, "otp")

  def from_beam(binary) do
    case stored(binary) do
      {:ok, translated} -> {:ok, translated}
      :error -> translate(binary)
    end
  end

  def stored(binary) do
    with {:ok, {module, md5}} <- :beam_lib.md5(binary),
         {:ok, contents} <- File.read(Path.join(@stored, Atom.to_string(module) <> ".etf")),
         {^md5, translated} <- :erlang.binary_to_term(contents) do
      {:ok, translated}
    else
      _ -> :error
    end
  end

  def translate(binary) do
    case :beam_lib.chunks(binary, [:debug_info]) do
      {:ok, {module, [debug_info: {:debug_info_v1, :erl_abstract_code, data}]}} ->
        {:ok, forms} = :erl_abstract_code.debug_info(:erlang_v1, module, data, [])
        from_forms(forms)

      _ ->
        {:error, :no_erlang_debug_info}
    end
  end

  def from_forms(forms) do
    options = [:to_core, :binary, :return_errors, :no_spawn_compiler_process]

    case :compile.noenv_forms(forms, options) do
      {:ok, module, core} -> {:ok, from_core(module, core, forms)}
      {:ok, module, core, _warnings} -> {:ok, from_core(module, core, forms)}
      {:error, errors, _warnings} -> {:error, errors}
    end
  end

  defp file(forms) do
    Enum.find_value(forms, "nofile", fn
      {:attribute, _, :file, {path, _}} -> List.to_string(path)
      _ -> nil
    end)
  end

  defp from_core(module, core, forms) do
    exports = MapSet.new(:cerl.module_exports(core), &:cerl.var_name/1)

    natives =
      for {fname, fun} <- :cerl.module_defs(core), nif_stub?(fun), into: MapSet.new(), do: :cerl.var_name(fname)

    env = %{vars: %{}, functions: Map.new(natives, &{&1, {:remote, module}}), expr: &expr/3}

    {definitions, state} =
      Enum.flat_map_reduce(:cerl.module_defs(core), %{helpers: [], counter: 0}, fn {fname, fun}, state ->
        {name, arity} = :cerl.var_name(fname)

        if name == :module_info or MapSet.member?(natives, {name, arity}) do
          {[], state}
        else
          start_definition()
          kind = if MapSet.member?(exports, {name, arity}), do: :def, else: :defp
          {clauses, state} = function_clauses(fun, env, state)
          {[{{name, arity}, kind, line_meta(fun), clauses}], state}
        end
      end)

    finish_module()

    %{
      module: module,
      file: file(forms),
      # Specifications use the same abstract format as Elixir's.
      specs: for({:attribute, _, :spec, _} = spec <- forms, do: spec),
      natives: Enum.sort(natives),
      definitions: definitions ++ Enum.reverse(state.helpers)
    }
  end

  # A function whose body is a case on its parameters becomes one clause
  # per case clause, each binding its parameters as well as its patterns.
  defp function_clauses(fun, env, state) do
    params = :cerl.fun_vars(fun)
    body = :cerl.fun_body(fun)

    # A match on a parameter such as {ok, V} = X stays an assignment.
    if :cerl.type(body) == :case and same_vars?(:cerl.case_arg(body), params) and assignment_case(body) == :error do
      clauses = Enum.reject(:cerl.case_clauses(body), &generated_failure?(&1, :function_clause))
      {env, params} = patterns(params, env)

      Enum.map_reduce(clauses, state, fn clause, state ->
        {env, patterns} = patterns(:cerl.clause_pats(clause), env)
        args = Enum.zip_with(patterns, params, fn pattern, param -> {:=, [], [pattern, param]} end)
        {guards, state} = guard(:cerl.clause_guard(clause), env, state)
        {body, state} = expr(:cerl.clause_body(clause), env, state)
        {{line_meta(clause), args, guards, body}, state}
      end)
    else
      {env, args} = patterns(params, env)
      {body, state} = expr(body, env, state)
      {[{line_meta(fun), args, [], body}], state}
    end
  end

  ## Expressions

  defp expr(node, env, state) do
    case :cerl.type(node) do
      :literal -> {Macro.escape(:cerl.concrete(node)), state}
      :var -> {variable(node, env), state}
      :values -> map_exprs(:cerl.values_es(node), env, state, &values/1)
      :tuple -> map_exprs(:cerl.tuple_es(node), env, state, &tuple/1)
      :cons -> map_exprs([:cerl.cons_hd(node), :cerl.cons_tl(node)], env, state, fn [h, t] -> cons(h, t) end)
      :seq -> map_exprs([:cerl.seq_arg(node), :cerl.seq_body(node)], env, state, &block/1)
      :let -> let_expr(node, env, state)
      :letrec -> letrec_expr(node, env, state)
      :case -> case_expr(node, env, state)
      :fun -> fun_expr(node, env, state)
      :apply -> apply_expr(node, env, state)
      :call -> call_expr(node, env, state)
      :primop -> primop_expr(node, env, state)
      :try -> try_expr(node, env, state)
      :catch -> catch_expr(node, env, state)
      :map -> map_expr(node, env, state)
      :binary -> binary_expr(node, env, state)
      other -> raise ArgumentError, "unsupported Core Erlang expression #{other}"
    end
  end

  defp exprs(nodes, env, state), do: Enum.map_reduce(nodes, state, &expr(&1, env, &2))

  defp map_exprs(nodes, env, state, build) do
    {items, state} = exprs(nodes, env, state)
    {build.(items), state}
  end

  defp variable(node, env) do
    case :cerl.var_name(node) do
      {name, arity} -> function_value(name, arity, env)
      _ -> lookup(env, node)
    end
  end

  # A local function used as a value: a capture, or a closure over the
  # captured variables of a lifted letrec helper.
  defp function_value(name, arity, env) do
    case env.functions do
      %{{^name, ^arity} => {:remote, module}} ->
        capture({{:., [], [module, name]}, [no_parens: true], []}, arity)

      %{{^name, ^arity} => {helper, []}} ->
        capture({helper, [], nil}, arity)

      %{{^name, ^arity} => {helper, names}} ->
        params = for _ <- 1..arity//1, do: fresh(:closure_arg)
        {:fn, [], [{:->, [], [params, {helper, [], captured(env, names) ++ params}]}]}

      _ ->
        capture({name, [erlang_local: true], nil}, arity)
    end
  end

  defp captured(env, names), do: Enum.map(names, &Map.fetch!(env.vars, &1))

  defp let_expr(node, env, state) do
    {value, state} = expr(:cerl.let_arg(node), env, state)
    {env, vars} = patterns(:cerl.let_vars(node), env)
    {body, state} = expr(:cerl.let_body(node), env, state)
    {block([{:=, [], [values(vars), value]}, body]), state}
  end

  defp case_expr(node, env, state) do
    {subject, state} = expr(:cerl.case_arg(node), env, state)

    case assignment_case(node) do
      {:ok, clause} ->
        {clause_env, [pattern]} = patterns(:cerl.clause_pats(clause), env)
        {body, state} = expr(:cerl.clause_body(clause), clause_env, state)
        {block([{:=, line_meta(clause), [pattern, subject]}, body]), state}

      :error ->
        case_clauses(node, subject, env, state)
    end
  end

  defp case_clauses(node, subject, env, state) do

    clauses =
      node
      |> :cerl.case_clauses()
      |> reachable_clauses(:cerl.case_arg(node), env)
      |> Enum.reject(&generated_failure?(&1, :case_clause))

    {clauses, state} =
      Enum.map_reduce(clauses, state, fn clause, state ->
        {clause_env, patterns} = patterns(:cerl.clause_pats(clause), env)
        {guards, state} = guard(:cerl.clause_guard(clause), clause_env, state)
        {body, state} = expr(:cerl.clause_body(clause), clause_env, state)
        {{:->, line_meta(clause), [[clause_head(values(patterns), guards)], body]}, state}
      end)

    {{:case, line_meta(node), [subject, [do: clauses]]}, state}
  end

  # A record update checks the record again. When the subject is already
  # known to match that record, the first clause matching any record of
  # that tag and size always matches, and the badrecord clause after it
  # cannot run.
  defp reachable_clauses(clauses, subject, env) do
    with :var <- :cerl.type(subject),
         {tag, size} <- known_record(env, subject),
         index when is_integer(index) <- Enum.find_index(clauses, &any_record_clause?(&1, tag, size)) do
      Enum.take(clauses, index + 1)
    else
      _ -> clauses
    end
  end

  defp fun_expr(node, env, state) do
    {clauses, state} = function_clauses(node, env, state)

    clauses =
      for {meta, args, guards, body} <- clauses do
        head = if guards == [], do: args, else: [{:when, [], args ++ guards}]
        {:->, meta, [head, body]}
      end

    {{:fn, line_meta(node), clauses}, state}
  end

  defp apply_expr(node, env, state) do
    {args, state} = exprs(:cerl.apply_args(node), env, state)
    op = :cerl.apply_op(node)
    meta = line_meta(node)

    case :cerl.var_name(op) do
      {name, arity} ->
        case env.functions do
          %{{^name, ^arity} => {:remote, module}} -> {remote(module, name, args, meta), state}
          %{{^name, ^arity} => {helper, names}} -> {{helper, meta, captured(env, names) ++ args}, state}
          _ -> {{name, [erlang_local: true] ++ meta, args}, state}
        end

      _ ->
        {{{:., [], [lookup(env, op)]}, meta, args}, state}
    end
  end

  defp call_expr(node, env, state) do
    {args, state} = exprs(:cerl.call_args(node), env, state)
    module = :cerl.call_module(node)
    name = :cerl.call_name(node)

    cond do
      :cerl.is_c_atom(module) and :cerl.is_c_atom(name) ->
        {remote(:cerl.atom_val(module), :cerl.atom_val(name), args, line_meta(node)), state}

      # `M:f(Args)` with a literal function is Elixir's `m.f(args)`, which
      # the compiler resolves when M is a literal module.
      :cerl.is_c_atom(name) and :cerl.is_c_var(module) ->
        {module, state} = expr(module, env, state)
        {{{:., [], [module, :cerl.atom_val(name)]}, line_meta(node), args}, state}

      true ->
        {[module, name], state} = exprs([module, name], env, state)
        {remote(:erlang, :apply, [module, name, args], line_meta(node)), state}
    end
  end

  defp letrec_expr(node, env, state) do
    case receive_loop(node) do
      {:ok, loop} -> receive_expr(loop, line_meta(node), env, state)
      :error -> lift_letrec(node, env, state)
    end
  end

  # letrec-bound functions become private module functions that receive
  # the variables they close over, including those that outer lifted
  # helpers they call capture, as leading parameters.
  defp lift_letrec(node, env, state) do
    defs = :cerl.letrec_defs(node)
    referenced = defs |> Enum.flat_map(fn {_, fun} -> :cerl_trees.free_variables(fun) end) |> Enum.uniq()

    outer =
      Enum.flat_map(referenced, fn
        {_, _} = key ->
          case env.functions do
            %{^key => {helper, names}} when helper != :remote -> names
            _ -> []
          end

        _ ->
          []
      end)

    free = (Enum.reject(referenced, &is_tuple/1) ++ outer) |> Enum.uniq() |> Enum.filter(&Map.has_key?(env.vars, &1))

    {functions, state} =
      Enum.reduce(defs, {env.functions, state}, fn {fname, _}, {functions, state} ->
        {name, arity} = :cerl.var_name(fname)
        helper = :"-#{name}-#{state.counter}-"
        {Map.put(functions, {name, arity}, {helper, free}), %{state | counter: state.counter + 1}}
      end)

    state =
      Enum.reduce(defs, state, fn {fname, fun}, state ->
        {helper, _} = functions[:cerl.var_name(fname)]
        helper_env = %{vars: %{}, functions: functions, expr: env.expr}
        {helper_env, leading} = patterns(Enum.map(free, &:cerl.c_var/1), helper_env)
        {clauses, state} = function_clauses(fun, helper_env, state)
        clauses = for {meta, args, guards, body} <- clauses, do: {meta, leading ++ args, guards, body}
        definition = {{helper, length(free) + :cerl.fun_arity(fun)}, :defp, line_meta(fun), clauses}
        %{state | helpers: [definition | state.helpers]}
      end)

    expr(:cerl.letrec_body(node), %{env | functions: functions}, state)
  end

  defp primop_expr(node, env, state) do
    {args, state} = exprs(:cerl.primop_args(node), env, state)

    case {:cerl.atom_val(:cerl.primop_name(node)), args} do
      {:match_fail, [reason]} -> {erlang(:error, [reason]), state}
      # Re-raising keeps the class that the innermost try handler caught.
      {:raise, [stack, reason]} -> {erlang(:raise, [Map.fetch!(env, :exception_class), reason, stack]), state}
      {:build_stacktrace, [raw]} -> {raw, state}
      # A rethrow with an explicit class, reason, and caught stacktrace,
      # which a catch handler binds through __STACKTRACE__.
      {:raw_raise, [class, reason, stack]} -> {erlang(:raise, [class, reason, stack]), state}
      # Binary comprehensions start from a writable empty binary.
      {:bs_init_writable, [_size]} -> {"", state}
      {name, _} -> raise ArgumentError, "unsupported Core Erlang primop #{name}"
    end
  end

  defp receive_expr(loop, meta, env, state) do
    {clauses, state} =
      Enum.flat_map_reduce(loop.clauses, state, fn clause, state ->
        case receive_clause(clause, loop.name) do
          :next ->
            {[], state}

          {:match, body} ->
            {clause_env, [pattern]} = patterns(:cerl.clause_pats(clause), env)
            # Bodies may name the peeked message, so it is bound as well.
            {clause_env, message} = bind(clause_env, loop.message)
            {guards, state} = guard(:cerl.clause_guard(clause), clause_env, state)
            {body, state} = expr(body, clause_env, state)
            head = clause_head({:=, [], [pattern, message]}, guards)
            {[{:->, line_meta(clause), [[head], body]}], state}
        end
      end)

    {after_clause, state} =
      case loop.timeout do
        nil ->
          {[], state}

        {timeout, action} ->
          {[timeout, action], state} = exprs([timeout, action], env, state)
          {[after: [{:->, [], [[timeout], action]}]], state}
      end

    # Elixir writes a receive without clauses with an empty do block.
    clauses = if clauses == [], do: {:__block__, [], []}, else: clauses
    {{:receive, meta, [[do: clauses] ++ after_clause]}, state}
  end

  # try Arg of <Vars> -> Body catch <Class, Reason, Stack> -> Handler
  defp try_expr(node, env, state) do
    {arg, state} = expr(:cerl.try_arg(node), env, state)
    {body_env, vars} = patterns(:cerl.try_vars(node), env)
    {body, state} = expr(:cerl.try_body(node), body_env, state)
    {catches, state} = catch_clauses(node, env, state)
    {{:try, line_meta(node), [[do: arg, else: [{:->, [], [[values(vars)], body]}], catch: catches]]}, state}
  end

  # A handler that is a case over the class, reason, and stacktrace becomes
  # Elixir catch clauses without the compiler-generated clause that
  # re-raises an unmatched exception, because Elixir re-raises it as well.
  # The stacktrace is bound only where the Erlang code uses it.
  defp catch_clauses(node, env, state) do
    case handler_clauses(:cerl.try_handler(node), :cerl.try_evars(node)) do
      {:ok, clauses} ->
        Enum.map_reduce(clauses, state, fn clause, state ->
          [class, reason, stack] = :cerl.clause_pats(clause)
          {clause_env, [class, reason]} = patterns([class, reason], env)
          used = :cerl_trees.free_variables(:cerl.c_seq(:cerl.clause_guard(clause), :cerl.clause_body(clause)))
          {clause_env, bind_stack} =
            if :cerl.var_name(stack) in used do
              {clause_env, stack} = bind(clause_env, stack)
              {clause_env, [{:=, [], [stack, {:__STACKTRACE__, [], nil}]}]}
            else
              {clause_env, []}
            end

          {guards, state} = guard(:cerl.clause_guard(clause), clause_env, state)
          {body, state} = expr(:cerl.clause_body(clause), clause_env, state)
          head = if guards == [], do: [class, reason], else: [{:when, [], [class, reason | guards]}]
          {{:->, line_meta(clause), [head, block(bind_stack ++ [body])]}, state}
        end)

      :error ->
        {handler_env, [class, reason, stack]} = patterns(:cerl.try_evars(node), env)
        {handler, state} = expr(:cerl.try_handler(node), Map.put(handler_env, :exception_class, class), state)
        handler = block([{:=, [], [stack, {:__STACKTRACE__, [], nil}]}, handler])
        {[{:->, [], [[class, reason], handler]}], state}
    end
  end

  # catch Expr: a throw yields its value, an exit {'EXIT', Reason}, and an
  # error {'EXIT', {Reason, Stacktrace}}.
  defp catch_expr(node, env, state) do
    {body, state} = expr(:cerl.catch_body(node), env, state)
    [thrown, exited, raised] = Enum.map([:thrown, :exited, :raised], &fresh/1)

    clauses = [
      {:->, [], [[:throw, thrown], thrown]},
      {:->, [], [[:exit, exited], {:EXIT, exited}]},
      {:->, [], [[:error, raised], {:EXIT, {raised, {:__STACKTRACE__, [], nil}}}]}
    ]

    {{:try, line_meta(node), [[do: body, catch: clauses]]}, state}
  end

  defp map_expr(node, env, state) do
    {base, state} = expr(:cerl.map_arg(node), env, state)

    Enum.reduce(:cerl.map_es(node), {base, state}, fn pair, {map, state} ->
      {[key, value], state} = exprs([:cerl.map_pair_key(pair), :cerl.map_pair_val(pair)], env, state)

      case :cerl.concrete(:cerl.map_pair_op(pair)) do
        :assoc -> {remote(:maps, :put, [key, value, map]), state}
        :exact -> {{:%{}, [], [{:|, [], [map, [{key, value}]]}]}, state}
      end
    end)
  end

  defp binary_expr(node, env, state) do
    {segments, state} =
      Enum.map_reduce(:cerl.binary_segments(node), state, fn segment, state ->
        {value, state} = expr(:cerl.bitstr_val(segment), env, state)
        {{:"::", [], [value, segment_spec(segment, env)]}, state}
      end)

    {{:<<>>, [], segments}, state}
  end
end
