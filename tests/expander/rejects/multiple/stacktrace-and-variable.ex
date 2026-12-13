# Rejected twice: __STACKTRACE__ after a rescue, then an undefined
# variable in the same function.
defmodule ExpanderReject do
  def f(fun) do
    try do
      fun.()
    rescue
      _ -> :error
    end

    {__STACKTRACE__, x}
  end
end
