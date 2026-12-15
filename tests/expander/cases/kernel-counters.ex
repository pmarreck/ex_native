# A range whose operand is a macro, which Elixir's .. expands before its
# own expansion takes the module's counter, and ExNative's after: the
# variables the macros bring carry counters in another order, which the
# comparison's allowance for counter values accepts as a renaming. A
# range of calls, and a range after it whose operands bring no counter.
defmodule ExpanderCase.KernelCounters do
  def ranges(first, rest, list) do
    a = first..(List.first(rest) || first)
    b = (first && 0)..length(list)
    c = 0..(byte_size("ab") - 1)
    {a, b, c, if(first, do: :yes)}
  end
end
