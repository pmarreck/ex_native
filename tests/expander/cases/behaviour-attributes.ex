defmodule FirstContract do
  @callback first() :: :ok
end

defmodule LastContract do
  @callback last() :: :ok
end

defmodule ExampleAdapter do
  @behaviour LastContract
  @behaviour FirstContract
  @external_resource "not-a-contract"
  def first, do: :ok
  def last, do: :ok
end

defmodule EmptyAdapter do
  def ping, do: :pong
end

defmodule SelectContracts do
  def callbacks(module) do
    for {:behaviour, declared} <- module.__info__(:attributes),
        contract <- declared,
        do: contract
  end
end

defmodule Reading do
  @selected SelectContracts.callbacks(ExampleAdapter)
  @empty SelectContracts.callbacks(EmptyAdapter)
  def main, do: IO.inspect({@selected, @empty})
end
