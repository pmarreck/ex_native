defmodule InspectOwn.Token do
  defstruct name: "x", secret: "hidden-marker"

  defimpl Inspect do
    def inspect(token, _opts), do: "#Token<" <> token.name <> ">"
  end
end

defmodule InspectOwn do
  # A struct's own inspector decides what is shown of it, also inside of
  # another value.
  def run do
    token = %InspectOwn.Token{name: "a"}
    IO.puts(inspect(token))
    IO.puts(inspect([token, %InspectOwn.Token{}]))
    IO.puts(inspect(%{id: 1, token: token}))
    IO.inspect({:ok, token})

    # An error message shows the struct without the hidden field.
    show(message(token))
    show(message({:ok, [token]}))
    show(missing_key(%{public: "visible", token: token}))
    :ok
  end

  defp show(message) do
    IO.inspect(
      hidden: not String.contains?(message, "hidden-marker"),
      named: String.contains?(message, "Token<")
    )

    IO.puts("public value shown: #{String.contains?(message, "visible")}")
  end

  defp message(value) do
    :none = value
    "none"
  rescue
    e in MatchError -> Exception.message(e)
  end

  defp missing_key(map) do
    Map.fetch!(map, :other)
    "none"
  rescue
    e in KeyError -> Exception.message(e)
  end
end
