defmodule StdlibCalls.Version.InvalidVersionError do
  def calls do
    for number <- 1..100, source <- ["bad-#{number}", <<255, number>>],
      do: {:message, [%Version.InvalidVersionError{version: source}]}
  end
end
