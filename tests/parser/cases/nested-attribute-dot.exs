# Accepted: an `@` inside another takes only bracket access, and a `.`
# applies to the outer one: `@@x.y` is `(@(@x)).y`, `@@x[1]` is
# `@((@x)[1])`.
@@x.y
@@@x.y
@@x[1]
@@x.y z
@@
:c.when
