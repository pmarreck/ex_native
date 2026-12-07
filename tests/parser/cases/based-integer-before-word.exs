# Accepted: a hexadecimal, octal or binary integer ends at its last digit
# of the base, and what follows starts the next token (`0x1For 2` is
# `31 or 2`); only a decimal number may not touch a letter.
0b10and 1
0x1For 2
0o7in [7]
0b1_0and 1
