# A guard of keyword pairs after a single head argument.
fn x when k: 1 -> 2 end
fn x when k: 1, j: 2 -> 3 end
fn x when k: 1 when j: 2 -> 3 end
case y do
  .. when k: a -> 2
end
(x when k: 1
-> 2)
