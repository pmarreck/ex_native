# `@` before `fn ... end` takes a bracket access after a space, as after a
# name.
@fn x -> 1 end [a]
x = @fn x -> 1 end [a] [b]
