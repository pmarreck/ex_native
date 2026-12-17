defmodule ExpanderReject do
  def f([x | xs] ++ tail), do: {x, xs, tail}
end
