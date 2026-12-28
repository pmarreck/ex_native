defmodule LoadTwice do
  @on_load :init
  @on_load :init
  def init, do: :ok
end
