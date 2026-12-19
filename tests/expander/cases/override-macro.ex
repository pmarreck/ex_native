defmodule RuleBehaviour do
  @macrocallback increment(integer()) :: integer()
  @callback twice(float()) :: float()
  @macrocallback twice(integer()) :: integer()
  @optional_callbacks twice: 1
  @callback apply_rule(integer()) :: integer()
end

defmodule RuleImpl do
  @behaviour RuleBehaviour
  @impl true
  defmacro increment(x), do: quote(do: unquote(x) + 1)
  @impl true
  def apply_rule(x), do: x + 1
  defoverridable RuleBehaviour
  @impl true
  defmacro increment(x), do: super(quote(do: unquote(x) * 2))
  @impl true
  def apply_rule(x), do: super(x * 2)
end

defmodule RuleClient do
  require RuleImpl
  def run do
    IO.inspect(RuleBehaviour.behaviour_info(:callbacks))
    IO.inspect(RuleBehaviour.behaviour_info(:optional_callbacks))
    IO.inspect({RuleImpl.increment(20), RuleImpl.apply_rule(20)})
  end
end
