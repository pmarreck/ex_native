# Accepted: quotes a name does not need, and single quotes around an atom,
# a keyword, a call, a charlist or a heredoc, are warned of.
:"ok"
:"ok?"
:"Ok"
:"a b"
:"a\n"
:'x'
["k": 1]
['k': 1]
['a b': 1]
x."f"()
x.'f'()
'abc'
'''
hi
'''
