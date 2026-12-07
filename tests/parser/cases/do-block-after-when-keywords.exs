# Keyword pairs after `when` in a call's argument leave a following `do`
# block to that call.
f x when k: g do
end
f -x when k: g do
end
