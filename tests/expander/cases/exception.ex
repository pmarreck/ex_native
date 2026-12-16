# The message field supplies a binary constructor and a default
# message callback. A user definition can replace the constructor.
defmodule ExpanderCase.LabelError do
  defexception [:tag, message: "missing"]
  def describe(x), do: if(x, do: :ok)
end

defmodule ExpanderCase.FixedError do
  defexception [:message]
  def exception(_), do: %__MODULE__{message: "override"}
end
