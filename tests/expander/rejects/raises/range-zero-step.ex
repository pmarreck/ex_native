defmodule ExpanderReject.RangeZeroStep do
  @step 0
  def run(first, last), do: first..last//@step
end
