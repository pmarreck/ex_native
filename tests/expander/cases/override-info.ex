defmodule PriceRules do
  @callback compute(integer()) :: integer()
  @callback compute(float()) :: float()
  @callback reset() :: integer()
  @optional_callbacks reset: 0
end

defmodule PriceBook do
  @behaviour PriceRules
  @impl true
  def compute(n), do: n + 1
  @impl true
  def reset, do: 0
  defoverridable PriceRules.behaviour_info(:optional_callbacks)
  @impl true
  def reset, do: super() + 1
end

defmodule PriceClient do
  def run do
    IO.inspect(PriceRules.behaviour_info(:callbacks))
    IO.inspect(PriceRules.behaviour_info(:optional_callbacks))
    IO.inspect({PriceBook.compute(4), PriceBook.reset()})
  end
end
