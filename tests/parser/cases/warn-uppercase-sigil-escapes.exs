# Accepted: an uppercase sigil's closing delimiter escaped with a backslash
# is warned of at the backslash, with every delimiter, after a grapheme
# cluster and inside an interpolation. Lowercase sigils, an escaped opening
# delimiter or backslash, and heredoc sigils are not.
~S(a\)b)
~S[a\]b] <> ~S{a\}b} <> ~S<a\>b>
~S|a\|b| <> ~S/a\/b/ <> ~S"a\"b" <> ~S'a\'b'
~HTML(é\)b\)c)
~R/a\/b/i
~S(🇫🇷\)b)
"#{~S(a\)b)}"
~s(a\)b)
~S(a\(b)
~S(a\\)
~S"""
a\"""
"""
