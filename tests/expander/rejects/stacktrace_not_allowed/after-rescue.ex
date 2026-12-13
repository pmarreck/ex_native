# Rejected: __STACKTRACE__ read after the rescue that could see it ended.
defmodule ExpanderReject do
  def f(fun) do
    try do
      fun.()
    rescue
      _ -> :error
    end

    __STACKTRACE__
  end
end
