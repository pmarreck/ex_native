defmodule ExpanderReject do
  def f(prefix ++ tail), do: {prefix, tail}
end
