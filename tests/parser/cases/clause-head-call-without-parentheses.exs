# Accepted: a call without parentheses may take several arguments as a
# clause head's first argument, and one as a later argument.
fn o a, b -> 1 end
fn x, o a -> 1 end
