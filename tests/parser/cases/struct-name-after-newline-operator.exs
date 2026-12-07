# Accepted: Elixir's tokenizer drops a newline before an operator that
# continues a line, so `%` followed by a newline and `..` or `//` names a
# struct with them (`%\n..{}` is `%..{}`).
%
..
{}
%
//x{}
