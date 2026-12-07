# Parentheses holding only newlines are an empty clause head, as `()` is.
fn (
) -> 1 end
fn (

) when x -> 1 end
f do
  (
  ) -> 1
end
