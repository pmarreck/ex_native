# Accepted: `&` is a capture placeholder only directly before a digit;
# before `?1` it captures the whole access.
&(&?1[:module] == Gettext.Macros)
&?a.b
