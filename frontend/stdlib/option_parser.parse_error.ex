defmodule OptionParser.ParseError do
  @moduledoc false

  def message(%{message: message}), do: message
end
