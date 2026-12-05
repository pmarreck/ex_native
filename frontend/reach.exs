defmodule ExNative.Frontend.Reach do
  @moduledoc false
  # Conservative reachability over captured Elixir definitions, used to keep
  # project loading proportional to the code an application can reach.
  #
  # `modules` maps a module to %{file: path, definitions: %{{name, arity} =>
  # {kind, clauses}}}, with clauses as stored in Elixir debug information.
  # The walk follows every clause of a reached function, direct local and
  # remote calls, function captures, and implementations of reached
  # protocols. It models closed-world dispatch for modules that appear as
  # values (child specifications, behavior callback modules, plugs, structs
  # and routes): such a module contributes the public functions that can be
  # invoked on it, namely those matching the name and arity of a reached
  # dynamic call site, a function name that appears as an atom value (MFA
  # tuples, child specifications, spawn/3), or a callback that standard
  # library and OTP code invokes. Implementations of protocols outside the
  # captured modules count as reached once their target module is reached,
  # since functions such as inspect/2 dispatch to them. Calls to modules
  # outside the captured set are external; calls through a runtime module
  # value are dynamic. Both are recorded with their sites.

  # Callbacks invoked by code outside the captured modules: GenServer and
  # gen_statem, Application, Supervisor child specifications, Exception,
  # Access, Plug, and :logger handlers and formatters.
  @time_zone_callbacks [
    time_zone_periods_from_wall_datetime: 2,
    time_zone_period_from_utc_iso_days: 2
  ]
  @external_callbacks MapSet.new(@time_zone_callbacks ++ [
    init: 1, handle_call: 3, handle_cast: 2, handle_info: 2, handle_continue: 2,
    terminate: 2, code_change: 3, code_change: 4, format_status: 1, format_status: 2,
    callback_mode: 0, handle_event: 4, terminate: 3,
    start: 2, stop: 1, prep_stop: 1, config_change: 3, start_phase: 3,
    child_spec: 1, exception: 1, message: 1, blame: 2,
    fetch: 2, get_and_update: 3, pop: 2, call: 2,
    log: 2, adding_handler: 1, removing_handler: 1, changing_config: 3,
    filter_config: 1, format: 2, check_config: 1, day_rollover_relative_to_midnight_utc: 0,
    naive_datetime_to_iso_days: 7, naive_datetime_from_iso_days: 1,
    datetime_to_string: 11, naive_datetime_to_string: 7,
    time_to_day_fraction: 4, time_from_day_fraction: 1,
    iso_days_to_beginning_of_day: 1, iso_days_to_end_of_day: 1,
    valid_date?: 3, valid_time?: 4, date_to_string: 3, time_to_string: 4
  ])

  # Functions in `stop` are external even when their module is captured,
  # because the compiler implements them natively.
  def walk(modules, roots, stop \\ MapSet.new()) do
    impls = implementations(modules)
    state = %{
      seen: MapSet.new(), modules: MapSet.new(), external: %{}, dynamic: [], generated: MapSet.new(),
      values: MapSet.new(), names: MapSet.new(), dispatched: MapSet.new(), by_name: %{}, stop: stop
    }
    visit_all(roots, modules, impls, state)
  end

  def public(module, modules) do
    for {{name, arity}, {:def, _}} <- modules[module].definitions, do: {module, name, arity}
  end

  def time_zone_callbacks(module, modules) do
    if Map.has_key?(modules, module) do
      for {^module, name, arity} = callback <- public(module, modules),
          {name, arity} in @time_zone_callbacks,
          do: callback
    else
      []
    end
  end

  # Protocol implementations from the generated __impl__/1 clauses.
  defp implementations(modules) do
    for {module, info} <- modules,
        {:ok, {_, clauses}} <- [Map.fetch(info.definitions, {:__impl__, 1})],
        reduce: %{protocol: %{}, target: %{}} do
      acc ->
        values = for {_, [key], [], value} <- clauses, is_atom(key), into: %{}, do: {key, value}
        {protocol, target} = {values[:protocol], values[:for]}
        acc = if is_atom(protocol), do: add(acc, :protocol, protocol, module), else: acc
        if is_atom(target) and is_atom(protocol) and not Map.has_key?(modules, protocol),
          do: add(acc, :target, target, module),
          else: acc
    end
  end

  defp add(acc, table, key, module),
    do: Map.update!(acc, table, &Map.update(&1, key, [module], fn list -> [module | list] end))

  defp visit_all([], _modules, _impls, state), do: state

  defp visit_all([mfa | rest], modules, impls, state) do
    {module, name, arity} = mfa
    cond do
      MapSet.member?(state.seen, mfa) ->
        visit_all(rest, modules, impls, state)

      Map.has_key?(modules, module) ->
        state = %{state | seen: MapSet.put(state.seen, mfa)}
        {extra, state} = reach_module(module, modules, impls, state)
        case Map.fetch(modules[module].definitions, {name, arity}) do
          {:ok, {_kind, clauses}} ->
            {next, state} = scan(clauses, module, modules, impls, state)
            visit_all(extra ++ next ++ rest, modules, impls, state)

          :error ->
            # Functions generated without source definitions, such as
            # __struct__/1 and protocol dispatch.
            state = %{state | generated: MapSet.put(state.generated, mfa)}
            visit_all(extra ++ protocol_targets(mfa, impls) ++ rest, modules, impls, state)
        end

      true ->
        visit_all(rest, modules, impls, state)
    end
  end

  defp reach_module(module, modules, impls, state) do
    if MapSet.member?(state.modules, module) do
      {[], state}
    else
      extra = Enum.flat_map(Map.get(impls.target, module, []), &public(&1, modules))
      {extra, %{state | modules: MapSet.put(state.modules, module)}}
    end
  end

  defp protocol_targets({protocol, name, arity}, impls) do
    for impl <- Map.get(impls.protocol, protocol, []), do: {impl, name, arity}
  end

  # Clauses are {meta, args, guards, body} tuples, which Macro.prewalk treats
  # as literals, so walk their parts.
  defp scan(clauses, module, modules, impls, state) do
    parts = for {_meta, args, guards, body} <- clauses, do: [args, guards, body]
    file = modules[module].file
    {_, {next, state}} =
      Macro.prewalk(parts, {[], state}, fn ast, {next, state} ->
        node(ast, module, file, modules, impls, next, state)
      end)
    {next, state}
  end

  # A visited call is replaced by its arguments so that the walk does not
  # count a callee module atom as a module value.
  defp node({{:., meta, [target, fun]}, call_meta, args}, module, file, modules, impls, next, state)
       when is_atom(fun) and is_list(args) do
    arity = length(args)
    cond do
      args == [] and not is_atom(target) and Keyword.get(call_meta, :no_parens, false) ->
        # Map field access, map.field.
        {target, {next, state}}

      is_atom(target) and Map.has_key?(modules, target) and not MapSet.member?(state.stop, {target, fun, arity}) ->
        mfa = {target, fun, arity}
        {args, {[mfa | protocol_targets(mfa, impls) ++ next], state}}

      is_atom(target) ->
        {args, {next, external(state, {target, fun, arity}, file, meta)}}

      true ->
        site = %{caller: module, function: {fun, arity}, file: file, line: meta[:line]}
        {more, state} = dispatched(state, {fun, arity}, modules)
        {[target | args], {more ++ next, %{state | dynamic: [site | state.dynamic]}}}
    end
  end

  defp node({:&, _, [{:/, _, [{{:., meta, [target, fun]}, _, []}, arity]}]}, _module, file, modules, _impls, next, state)
       when is_atom(target) and is_atom(fun) and is_integer(arity) do
    mfa = {target, fun, arity}
    if Map.has_key?(modules, target) and not MapSet.member?(state.stop, mfa),
      do: {:ok, {[mfa | next], state}},
      else: {:ok, {next, external(state, mfa, file, meta)}}
  end

  defp node({:&, _, [{:/, _, [{fun, _, context}, arity]}]}, module, _file, _modules, _impls, next, state)
       when is_atom(fun) and is_atom(context) and is_integer(arity) do
    {:ok, {[{module, fun, arity} | next], state}}
  end

  # Default arguments call the full definition through super.
  defp node({:super, meta, args}, module, file, modules, impls, next, state) when is_list(args) do
    case meta[:super] do
      {_kind, name} when is_atom(name) -> node({name, meta, args}, module, file, modules, impls, next, state)
      _ -> {args, {next, state}}
    end
  end

  defp node({fun, _meta, args} = ast, module, _file, modules, _impls, next, state)
       when is_atom(fun) and is_list(args) do
    if Map.has_key?(modules[module].definitions, {fun, length(args)}) and
         not MapSet.member?(state.stop, {module, fun, length(args)}),
      do: {ast, {[{module, fun, length(args)} | next], state}},
      else: {ast, {next, state}}
  end

  defp node(atom, _module, _file, modules, impls, next, state) when is_atom(atom) do
    {more, state} =
      if Map.has_key?(modules, atom),
        do: value_module(state, atom, modules, impls),
        else: value_name(state, atom)
    {atom, {more ++ next, state}}
  end

  defp node(ast, _module, _file, _modules, _impls, next, state), do: {ast, {next, state}}

  # A module used as a value contributes the functions dispatch can reach,
  # and a struct module the standard library protocol implementations that
  # functions such as inspect/2 select for it.
  defp value_module(state, module, modules, impls) do
    if MapSet.member?(state.values, module) do
      {[], state}
    else
      functions = public(module, modules)
      by_name =
        Enum.reduce(functions, state.by_name, fn {_, name, arity}, index ->
          Map.update(index, name, [{module, arity}], &[{module, arity} | &1])
        end)
      state = %{state | values: MapSet.put(state.values, module), by_name: by_name}
      dispatch =
        for {_, name, arity} = mfa <- functions,
            MapSet.member?(state.dispatched, {name, arity}) or MapSet.member?(state.names, name) or
              MapSet.member?(@external_callbacks, {name, arity}),
            do: mfa
      targets = Enum.flat_map(Map.get(impls.target, module, []), &public(&1, modules))
      {dispatch ++ targets, state}
    end
  end

  defp value_name(state, name) do
    if MapSet.member?(state.names, name) do
      {[], state}
    else
      state = %{state | names: MapSet.put(state.names, name)}
      {for({module, arity} <- Map.get(state.by_name, name, []), do: {module, name, arity}), state}
    end
  end

  defp dispatched(state, key, modules) do
    if MapSet.member?(state.dispatched, key) do
      {[], state}
    else
      {name, arity} = key
      state = %{state | dispatched: MapSet.put(state.dispatched, key)}
      more =
        for module <- state.values, Map.has_key?(modules[module].definitions, key),
            match?({:def, _}, modules[module].definitions[key]),
            do: {module, name, arity}
      {more, state}
    end
  end

  defp external(state, mfa, file, meta) do
    site = {file, meta[:line]}
    %{state | external: Map.update(state.external, mfa, [site], &[site | &1])}
  end
end
