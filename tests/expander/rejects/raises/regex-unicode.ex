defmodule ExpanderReject.RegexUnicode do
  def run, do: ~r/\x{110000}/u
end
