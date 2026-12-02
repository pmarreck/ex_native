defmodule ExNative.Std.Protocol.UndefinedError do
  @moduledoc false

  def message(%{protocol: String.Chars, value: %Regex{} = regex, description: ""}) do
    <<"protocol String.Chars not implemented for Regex (a struct)\n\nGot value:\n\n    ",
      inspect(regex, pretty: true)::binary, ?\n>>
  end
end
