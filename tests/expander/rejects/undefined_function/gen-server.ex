defmodule CallbackWarning do
  use GenServer
  def init(x), do: {:ok, x}
  def handle_call(request, from, state), do: super(request, from, state)
  def handle_info(message, state), do: super(message, state)
  def handle_cast(request, state), do: super(request, state)
  def terminate(reason, state), do: super(reason, state)
  def code_change(old, state, extra), do: super(old, state, extra)
  def child_spec(arg), do: super(arg)
  def unknown, do: missing()
end
