defmodule ExNative.Std.Erlang.Sets do
  @moduledoc false

  # Version 2 stores elements as map keys with exact numeric identity.
  def is_element(element, set) when is_map(set), do: :maps.is_key(element, set)
end
