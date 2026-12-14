# A try Elixir warns of as it expands: one whose only clause besides do
# is else, which a case says plainly, and one whose rescue comes after
# its catch, in a try and in the try a definition's body makes, which
# Elixir names after the definition.
defmodule ExpanderCase.WarningsTry do
  def only_else(x) do
    try do
      x
    else
      y -> y
    end
  end

  def catch_first(x) do
    try do
      x
    catch
      :throw, value -> value
    rescue
      error -> error
    end
  end

  def rescue_first(x) do
    try do
      x
    rescue
      error -> error
    catch
      value -> value
    end
  end

  def implicit(x) do
    x
  catch
    value -> value
  rescue
    error -> error
  end
end
