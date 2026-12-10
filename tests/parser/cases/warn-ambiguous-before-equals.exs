# Accepted: an atom or identifier ending in `!` or `?` directly before `=`
# is ambiguous, a keyword or a name before ` =` or `==` is not.
foo?=1
x = :ok!=y
foo! ==b
foo!==b
:Foo?=1
[foo?: 1]
foo? = 1
x.foo?=1
éa?=1
