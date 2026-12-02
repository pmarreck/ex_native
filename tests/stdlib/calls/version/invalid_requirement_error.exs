defmodule StdlibCalls.Version.InvalidRequirementError do
  def calls do
    for number <- 1..100, source <- ["~> missing-#{number}", <<255, number>>],
      do: {:message, [%Version.InvalidRequirementError{requirement: source}]}
  end
end
