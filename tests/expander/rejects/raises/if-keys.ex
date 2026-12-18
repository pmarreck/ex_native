defmodule Malformed do
  def main, do: if(false, oops: 1, else: 2)
end
