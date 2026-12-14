# Rejected: undefined local calls in conditions Elixir's type checker
# visits more than once, and in a cond that is a case's subject, which it
# visits once: when it visits the subject again it reuses what it found.
defmodule ExpanderRejectUndefinedCached do
  def subject(x) do
    case (cond do
            subject_missing(x) -> 1
            true -> 2
          end) do
      n -> n
    end
  end

  def conditions do
    cond do
      first_missing() -> 1
      second_missing() -> 2
      true -> 3
    end
  end
end
