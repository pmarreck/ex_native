defmodule ExNative.Std.Version.InvalidRequirementError do
  @moduledoc false

  def message(%{requirement: requirement}), do: <<"invalid requirement: ", inspect(requirement)::binary>>
end
