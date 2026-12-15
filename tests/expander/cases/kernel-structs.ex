# Kernel's is_struct in a guard and in a body, and ~s of plain text, as
# ExNative's own Kernel runs them.
defmodule ExpanderCase.KernelStructs do
  def guarded(x) when is_struct(x), do: :struct
  def guarded(_), do: :other

  def tested(x), do: {is_struct(x), ~s(plain text)}
end
