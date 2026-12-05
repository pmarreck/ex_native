defmodule ExNative.Std.Erlang.String do
  @moduledoc false

  def next_codepoint(chardata), do: :unicode_util.cp(chardata)
  def next_grapheme(chardata), do: :unicode_util.gc(chardata)
end
