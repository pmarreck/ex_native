# Accepted: a 2-tuple literal led by `:when` as the last clause argument is
# no guard to unwrap.
fn y when a, {:when, b} -> 1 end
