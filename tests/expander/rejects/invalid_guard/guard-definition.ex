defmodule ExpanderReject do
  defguardp valid(x) when String.valid?(x)
end
