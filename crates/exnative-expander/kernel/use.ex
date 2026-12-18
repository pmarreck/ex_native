# Expand the module in the caller, then let the caller expand the required
# macro with its original, unevaluated argument. Each require takes effect
# before the corresponding call and before the next member of a group.
defmacro use(target), do: use_targets(target, [], __CALLER__)
defmacro use(target, options), do: use_targets(target, options, __CALLER__)

defp use_targets({{:., _, [base, :{}]}, _, members}, options, caller) do
  base = Macro.expand(base, caller)
  {:__block__, [], use_members(members, base, options, caller)}
end

defp use_targets(target, options, caller) do
  {:__block__, [], [using(Macro.expand(target, caller), options)]}
end

defp use_members([], _, _, _), do: []

defp use_members([{:__aliases__, _, parts} | rest], base, options, caller) do
  target = Macro.expand({:__aliases__, [], [base | parts]}, caller)
  [using(target, options) | use_members(rest, base, options, caller)]
end

defp using(module, options) when :erlang.is_atom(module) do
  require_module = {:require, [context: Kernel], [module]}
  invoke = {{:., [], [module, :__using__]}, [], [options]}
  {:__block__, [], [require_module, invoke]}
end

defp using(_, _), do: unverified(:use)
