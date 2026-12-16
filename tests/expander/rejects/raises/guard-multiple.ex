defmodule ExpanderReject do
  defguard valid(x) when is_number(x) when is_atom(x)
end
