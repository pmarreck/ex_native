# Rejected: an else block with do after it, whose do the end closes, so
# the if's do has no end, which Elixir hints at.
if a do b else do c end
