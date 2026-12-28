defmodule LoadArity do
  @on_load {:init, 1}
  def init(x), do: x
end
