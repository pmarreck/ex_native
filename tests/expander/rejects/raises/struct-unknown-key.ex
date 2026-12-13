# Rejected: a struct built with a key it lacks.
defmodule ExpanderReject do
  def f, do: %Date{year: 1, month: 1, day: 1, era: 2}
end
