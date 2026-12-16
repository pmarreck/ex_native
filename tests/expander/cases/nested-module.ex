defmodule ExpanderCase.Outer do
  defmodule Child do
    defstruct [:id]
    defmacro tag, do: :child
  end

  defmodule Reader do
    def read(%Child{id: id}), do: id
  end

  def make(id), do: %Child{id: id}
end

defmodule ExpanderCase.Later do
  alias ExpanderCase.Outer.Child
  require Child
  def use_child(id), do: {Child.tag(), %Child{id: id}}
end
