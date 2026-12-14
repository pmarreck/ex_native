# Rejected: a definition of is_record/2, which the Erlang compiler
# reserves.
defmodule ExpanderRejectIsRecord do
  def is_record(term, tag), do: {term, tag}
end
