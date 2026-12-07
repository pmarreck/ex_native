# Accepted: a second argument list calls the first call's result whether
# or not a space comes before it (after `)` Elixir's tokenizer does not
# tell), after a named call and after a dot call; a do block attaches to
# the outer call.
f() ()
x.()()
x.(1) (2)
x.()() do 1 end
