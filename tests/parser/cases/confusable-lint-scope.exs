# Accepted: only names outside interpolations turn on the confusable
# lint; a name before `do` turns it on but is not compared.
a = 1
"#{а}"
fóo do
end
