defmodule DuplicateDefault do
  def main, do: :ok
  def describe(label \\ "first"), do: label
  def describe(label \\ "second"), do: label
end
