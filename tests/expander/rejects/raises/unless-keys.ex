defmodule Malformed do
  def main, do: unless(false, do: 1, else: 2, else: 3)
end
