# Accepted: keyword pairs may follow `when` where no comma separates
# siblings: a sole argument in parentheses, a first argument without them.
f(x when a: 1)
g x when a: 1
@spec f(x) :: y when x: 1, y: 2
