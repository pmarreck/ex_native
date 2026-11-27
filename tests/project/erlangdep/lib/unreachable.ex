# Code after an expression that always raises never runs, so the compiler
# does not type it. Keyword.validate!/2 with an empty list builds its error
# message from a case that no empty list can match.
defmodule Unreachable do
  def run do
    IO.inspect(Keyword.validate!([], type: :temporary, mode: :serial))
    IO.inspect(Keyword.validate!([type: :permanent], type: :temporary, mode: :serial))
  end
end
