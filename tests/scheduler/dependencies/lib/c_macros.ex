defmodule SchedulerDependencies.Macros do
  defmacro double(n), do: quote(do: unquote(n) * 2)
end
