# Accepted: after `?\`, one character, as unescape_map/1 maps it; a
# character with an escape of its own, after `?` or `?\`, and a letter
# with no escape after `?\` are warned of (`?\x` is the letter x).
[? , ?	, ?\ , ?\	, ?\n, ?\\, ?\Q, ?\9, ?\x]
x = ?\

y = ?

