defmodule UncaughtKey.Token do
  defstruct name: "x", secret: "hidden-marker"

  defimpl Inspect do
    def inspect(token, _opts), do: "#Token<" <> token.name <> ">"
  end
end

defmodule UncaughtKey do
  # Each entry other than run/0 ends with an uncaught error. The report
  # names the built-in with its arguments, and then the callers.
  def run, do: IO.inspect(outer(data(), :id))

  def fetch do
    value = outer(data(), :c)
    {:done, value}
  end

  def own do
    tokens = %{"k" => %UncaughtKey.Token{}, "l" => %UncaughtKey.Token{name: "l"}}
    value = outer(tokens, "missing")
    {:done, value}
  end

  def field do
    value = dotted(data())
    {:done, value}
  end

  # The compiler knows that this map lacks the key.
  def known do
    value = dotted(%{id: 1})
    {:done, value}
  end

  # The order of these two atoms is fixed in Erlang's VM.
  def update do
    value = changed(data())
    {:done, value}
  end

  def data, do: Map.new([{:id, 1}, {:name, 2}])

  def outer(map, key) do
    value = read(map, key)
    {:outer, value}
  end

  def read(map, key) do
    value = Map.fetch!(map, key)
    {:ok, value}
  end

  def changed(map) do
    value = %{map | missing: 1}
    {:ok, value}
  end

  def dotted(map) do
    first = map.id
    second = map.missing
    {first, second}
  end
end
