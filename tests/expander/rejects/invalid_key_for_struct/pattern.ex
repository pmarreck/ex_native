# Rejected: a struct pattern with a key that is not an atom.
defmodule ExpanderReject do
  def f(%Range{"first" => x}), do: x
end
