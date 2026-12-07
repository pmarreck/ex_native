# Where numbers end: `_` between digits anywhere, an exponent with either
# case, underflow to zero, leading zeros, and a dot call on an integer.
[1.0e1_0, 1.5E3, 1.0e-400, 1.0e-320, 01, 1_000.000_1]
1._5
1.e5
0x1For 2
