# After a name ending in an operator or a quote, `fn` starts an argument
# with no space before it.
me.@fn x -> 1 end
me.
@fn x -> 1 end [a]
me.+fn x -> 1 end
me."f"fn x -> 1 end
