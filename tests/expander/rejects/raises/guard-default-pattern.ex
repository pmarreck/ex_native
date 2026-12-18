defmodule BadGuard do
  defguard pair({x, y} \\ {0, 0}) when x > y
end
