defmodule StdlibCalls.OptionParser.ParseError do
  def calls do
    for number <- 1..100,
      do: {:message, [%OptionParser.ParseError{message: "invalid option --field-#{number}"}]}
  end
end
