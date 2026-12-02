defmodule ExNative.Std.Version.InvalidVersionError do
  @moduledoc false

  def message(%{version: version}), do: <<"invalid version: ", inspect(version)::binary>>
end
