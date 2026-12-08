# After `us.` and a newline, `receive do` keeps the indentation of
# `x = us.`, so the `end` on line 9 closes a less indented `do`, and
# Elixir names it in its hint for the `end` that closes nothing.
x = us.
        receive do
          case a do
            b -> c
          end
        end
    end
