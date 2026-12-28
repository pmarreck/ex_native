defmodule LoadMacro do
  @on_load :init
  defmacro init(), do: :ok
end
