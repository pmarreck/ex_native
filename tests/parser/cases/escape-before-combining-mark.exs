# Accepted: Elixir reads a backslash and the grapheme cluster after it,
# then the rest as text, so a combining mark after an escape's last
# character takes no column of its own; an escaped quote or closer, and
# `\#{`, are read with their backslash, and a mark after them counts.
a = ["\x1Eͭ", 1]
b = ["\é", 2]
c = ["\#{ͭ", 3]
d = ["\"ͭ", 4]
e = [~s(\é), 5]
f = [~S(\é), 6]
g = [~s(\)ͭ), 7]
h = ['\x1Eͭ', 8]
i = [:"\x1Eͭ", 9]
j = ["\u{1F600}́", 10]
k = [~s(\#{ͭ), 11]
l = ["\q́", 12]
