# dbg evaluates its options before the expression. Only the display
# copy is escaped. The expression itself runs once in the caller.
defmacro dbg() do
  vars = {:binding, [context: Kernel, imports: [{0, Kernel}, {1, Kernel}]], []}
  debug_value(vars, [], __CALLER__)
end

defmacro dbg(expr), do: debug_value(debug_source(expr), [], __CALLER__)
defmacro dbg(expr, options), do: debug_value(debug_source(expr), options, __CALLER__)

# Imported and qualified calls arrive with different argument metadata.
# Keep exactly what dispatch provided in the escaped copy.
defp debug_source({op, _, _} = expr) do
  # These forms need separate reports for their intermediate results.
  case :lists.member(op, [:|>, :and, :or, :&&, :||, :case, :if, :unless, :cond, :with, :__block__]) do
    true -> unverified({:dbg, op})
    false -> expr
  end
end
defp debug_source(value), do: value

defp debug_value(expr, options, caller) do
  case context(caller) do
    nil ->
      header = :exnative_debug.header(
        :maps.get(:file, caller), :maps.get(:line, caller),
        :maps.get(:module, caller), :maps.get(:function, caller)
      )
      opts = {:options, [], Macro}
      result = {:to_debug, [], Macro}
      data = {:{}, [], [:value, Macro.escape(expr), expr]}
      {:__block__, [], [
        {:=, [], [opts, options]},
        {:=, [], [result, data]},
        {{:., [], [Macro, :__dbg__]}, [], [result, header, opts]}
      ]}
    other -> unverified({:dbg, other})
  end
end
