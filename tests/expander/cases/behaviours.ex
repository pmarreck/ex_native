defmodule ExpanderCase.App do
  @behaviour Application

  @impl true
  def start(_type, _args), do: :ignore

  @impl Application
  def stop(_state), do: :ok

  def behaviours, do: @behaviour
end

defmodule ExpanderCase.Text do
  @behaviour String.Chars
  @behaviour List.Chars

  @impl String.Chars
  def to_string(_), do: "sample"

  @impl true
  def to_charlist(_), do: ~c"sample"

  @impl false
  def helper(x \\ nil), do: x
  def behaviours, do: @behaviour
end
