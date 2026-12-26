defmodule ExNative.Std.ExUnit.Assertions do
  @moduledoc false

  def flunk, do: flunk("Flunked!")

  # Keep the binary guard at the public function boundary. A non-binary
  # custom message fails here before constructing an AssertionError.
  def flunk(message) when is_binary(message) do
    raise ExUnit.AssertionError, message: message
  end
end
