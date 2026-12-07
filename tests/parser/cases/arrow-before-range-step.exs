# Accepted: `=>` is never a captured name, so `=>//` is an arrow before a
# unary `//`.
%{
  1 =>// :a,
  "GitHub" =>// @source_url
}
