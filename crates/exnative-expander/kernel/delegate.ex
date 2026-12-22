# Keep defaults on the public head. Only the bound variables belong
# in the forwarded call. The ordinary definition machinery generates
# the shorter arities and evaluates each default at the call site.
defmacro defdelegate({:when, _, [_, guard]}, _) do
  :erlang.error({:delegate_guard, guard})
end

defmacro defdelegate({name, _, params}, options) when :erlang.is_atom(name) do
  args = case params do
    nil -> []
    items when :erlang.is_list(items) -> items
  end
  caller = __CALLER__
  owner = :maps.get(:module, caller)
  {module, target} = delegate_options(options, caller)
  forwarded = case target do
    {:as, other} -> other
    nil -> name
  end
  case {module, forwarded} do
    {nil, _} -> :erlang.error(:missing_delegate_target)
    {false, _} -> :erlang.error(:missing_delegate_target)
    {^owner, ^name} -> :erlang.error(:recursive_delegate)
    _ ->
      body = {{:., [], [module, forwarded]}, [], delegate_args(args)}
      {:def, [], [{name, [], args}, [do: body]]}
  end
end

# Options use keyword order. Validate every option and keep the first
# value of each key, including a literal nil for a function name.
defp delegate_options([], _), do: {nil, nil}
defp delegate_options([{:to, dest} | rest], env) do
  {_, target} = delegate_options(rest, env)
  case Macro.expand(dest, env) do
    module when :erlang.is_atom(module) -> {module, target}
    _ -> unverified(:computed_delegate_target)
  end
end
defp delegate_options([{:as, target} | rest], env) when :erlang.is_atom(target) do
  {dest, _} = delegate_options(rest, env)
  {dest, {:as, target}}
end
defp delegate_options(_, _), do: unverified(:delegate_options)

defp delegate_args([]), do: []
defp delegate_args([{:\\, _, [variable, _]} | tail]), do: delegate_args([variable | tail])
defp delegate_args([{name, _, context} = variable | tail])
    when :erlang.is_atom(name) and :erlang.is_atom(context) do
  [variable | delegate_args(tail)]
end
defp delegate_args(_), do: unverified(:delegate_parameter)
