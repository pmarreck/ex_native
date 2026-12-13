# Elixir's own modules: required, imported whole and by :only, and called,
# their functions told from their macros by the table of Elixir's modules.
defmodule ExpanderElixirModules do
  require Integer
  import String, only: [trim: 1]

  def parse_trimmed(text), do: Integer.parse(trim(text))

  def digits_of(n), do: Integer.digits(n)

  def whole(list) do
    import Enum
    count(list)
  end

  def functions_only(text) do
    import Integer, only: :functions
    parse(text, 16)
  end
end
