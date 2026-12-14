# Imports Elixir warns of as it expands them: functions named as
# special forms, which an import cannot shadow and discards, whether
# imported with the rest of a module or named by :only, which then also
# finds them undefined.
defmodule ExpanderCase.SpecialFormNames do
  def case(subject, clauses), do: {subject, clauses}
  def receive(clauses), do: clauses
  def super(value), do: value
  def plain(value), do: value
end

defmodule ExpanderCase.WarningsSpecialForms do
  import ExpanderCase.SpecialFormNames

  def everything(x), do: plain(x)
end

defmodule ExpanderCase.WarningsSpecialFormsOnly do
  import ExpanderCase.SpecialFormNames, only: [plain: 1, case: 2, super: 1]

  def listed(x), do: plain(x)
end
