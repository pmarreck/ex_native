# Modules Elixir warns of as it defines them again: each was defined
# earlier in the file, one named by an alias and one by an Erlang atom,
# and the second definition has functions of its own.
defmodule ExpanderCase.Redefined do
  def run, do: :first
end

defmodule ExpanderCase.Redefined do
  def run, do: :second
  def other, do: :other
end

defmodule :expander_case_redefined do
  def run, do: :first
end

defmodule :expander_case_redefined do
  def run, do: :second
end
