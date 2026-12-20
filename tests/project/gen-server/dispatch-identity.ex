defmodule Receiver do
  def report(parent), do: send(parent, {:started, self(), :alias})
  def dispatch([{_, value}]), do: IO.inspect({:alias, value})
end

defmodule :Receiver do
  def report(parent), do: send(parent, {:started, self(), :atom})
  def dispatch([{_, value}]), do: IO.inspect({:atom, value})
end

defmodule DispatchIdentity do
  def run do
    first = spawn(Receiver, :report, [self()])
    second = spawn(:Receiver, :report, [self()])
    receive do {:started, ^first, result} -> IO.inspect(result) end
    receive do {:started, ^second, result} -> IO.inspect(result) end
    {:ok, _pid} = Registry.start_link(keys: :unique, name: :identity_registry)
    {:ok, _} = Registry.register(:identity_registry, :entry, :Receiver)
    :ok = Registry.dispatch(:identity_registry, :entry, {Receiver, :dispatch, []})
    :ok = Registry.dispatch(:identity_registry, :entry, {:Receiver, :dispatch, []})
  end
end
