# Accepted: a clause may start after a `;`, and a `->` right after a
# separator records its newlines: a newline's count, or those after a `;`.
(;-> 1)
(;
-> 1)
(

-> 1)
fn;
-> 1 end
case x do;
-> 1 end
(a -> 1;
-> 2)
(; a -> 1)
