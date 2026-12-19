defmodule ScoreContract do
  @callback read(integer()) :: integer()
  @callback reset() :: integer()
  @optional_callbacks reset: 0
  @callback multiply(integer()) :: integer()
  @optional_callbacks multiply: 1
  @spec value(integer()) :: integer()
  def value(n), do: n * 2
end

defmodule Score do
  @behaviour ScoreContract
  @impl true
  def read(n), do: ScoreContract.value(n)
  @impl true
  def reset(), do: 1
  defoverridable ScoreContract
  @impl true
  def read(n), do: super(n + 1)
  @impl true
  def reset(), do: super() + 2
end

defmodule ScoreClient do
  def run do
    IO.inspect({Score.read(20), Score.reset()})
  end
end
