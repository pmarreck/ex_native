# Module-level expressions share bindings in source order. Function
# definitions and attribute reads see the values available at that point.
defmodule ExpanderCase.ModuleBody do
  base = Integer.pow(2, 4)
  @initial base + 1
  def first, do: @initial

  was_set = Module.has_attribute?(__MODULE__, :initial)
  previous = Module.delete_attribute(__MODULE__, :initial)
  @absent Module.get_attribute(__MODULE__, :initial, :missing)
  :ok = Module.put_attribute(__MODULE__, :initial, previous * 2)

  base = base + previous
  @later {base, was_set, Module.get_attribute(__MODULE__, :initial)}
  @defined {Module.open?(__MODULE__), Module.defines?(__MODULE__, {:first, 0}),
            Module.defines?(__MODULE__, {:second, 0}),
            Module.defines?(__MODULE__, {:first, 0}, :def),
            Module.defines?(__MODULE__, {:first, 0}, :defp)}
  def second, do: {@absent, @later, @defined}

  Module.register_attribute(__MODULE__, :items, accumulate: true, persist: true)
  @items :red
  Module.put_attribute(__MODULE__, :items, :green)
  @items :blue
  @last Module.get_last_attribute(__MODULE__, :items)
  def items, do: {@items, @last}
end

defmodule ExpanderCase.Registered do
  Module.register_attribute(__MODULE__, :zebra, persist: true)
  Module.register_attribute(__MODULE__, :beta, accumulate: true, persist: true)
  Module.register_attribute(__MODULE__, :gamma, persist: true)
  fresh = {Module.has_attribute?(__MODULE__, :zebra),
           Module.get_attribute(__MODULE__, :zebra, :absent),
           Module.get_last_attribute(__MODULE__, :beta, :none)}
  @zebra :initial
  @beta 1
  @beta 2
  deleted = {Module.delete_attribute(__MODULE__, :zebra), Module.delete_attribute(__MODULE__, :beta)}
  @observed {fresh, deleted, Module.has_attribute?(__MODULE__, :zebra),
             Module.has_attribute?(__MODULE__, :beta), @beta}
  @beta 3
  @gamma 8
  @zebra :final
  @beta 4
  def read, do: {@observed, @zebra, @beta, @gamma}
end

defmodule ExpanderCase.BodyStruct do
  value = 7
  defstruct count: value + 1
end

defmodule ExpanderCase.BodyError do
  Module.register_attribute(__MODULE__, :value, persist: true)
  @value :one
  defexception [:message]
  def val, do: @value
end

defimpl String.Chars, for: ExpanderCase.BodyError do
  Module.register_attribute(__MODULE__, :value, persist: true)
  @value :two
  def to_string(_), do: "message"
  def val, do: @value
end
