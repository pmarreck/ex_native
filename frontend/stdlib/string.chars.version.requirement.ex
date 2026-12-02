defmodule ExNative.Std.String.Chars.Version.Requirement do
  @moduledoc false

  def to_string(%Version.Requirement{source: source}), do: source
end
