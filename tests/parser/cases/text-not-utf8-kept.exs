# Text whose escapes leave bytes that are not UTF-8 where Elixir keeps
# them: interpolated strings, charlists, atoms and keys, which are built
# when the code runs, and sigils; and a sigil name at the atom limit.
"a#{b}\xFF"
'a#{b}\xFF'
'''
a#{b}\xFF
'''
:"a#{b}\xFF"
["a#{b}\xFF": 1]
~c"\xFF"
~AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"x"
