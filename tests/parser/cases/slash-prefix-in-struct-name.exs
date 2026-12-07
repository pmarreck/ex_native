# `//` may begin a struct's name, as a prefix of what follows, even after
# another prefix and a newline (Elixir's tokenizer drops the newline).
%// x{}
%//
x{}
%-
// x{}
%!
// x{}
%// // x{}
%// ... x{}
%// ...{}
%// ..{}
