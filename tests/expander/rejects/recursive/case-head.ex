# Rejected: a case clause's pattern whose variables depend on themselves,
# after a definition whose pattern defines its variables together.
defmodule ExpanderRejectRecursiveCaseHead do
  def together({{a} = b} = c), do: {a, b, c}

  def run(value) do
    case value do
      {a, b} = {b, a} -> {a, b}
    end
  end
end
