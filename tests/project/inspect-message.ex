defmodule InspectMessage.Token do
  defstruct name: "x", secret: "hidden-marker"

  defimpl Inspect do
    def inspect(token, _opts), do: "#Token<" <> token.name <> ">"
  end
end

defmodule InspectMessage.Money do
  defstruct amount: 0, currency: :usd

  # The text has the characters that separate the items of a container.
  defimpl Inspect do
    def inspect(%{currency: :usd} = money, _opts),
      do: Integer.to_string(money.amount) <> ", {plain} \"cash\": \n]"

    def inspect(money, _opts), do: "[" <> Integer.to_string(money.amount) <> "] | other"
  end
end

defmodule InspectMessage.Steps do
  defstruct steps: [], secret: "hidden-marker"

  # A message does not call an inspector that loops. It shows no field.
  defimpl Inspect do
    def inspect(value, _opts), do: "#InspectMessage.Steps<" <> text(value.steps) <> ">"

    defp text([]), do: "..."
    defp text([_ | rest]), do: text(rest)
  end
end

defmodule InspectMessage.Failure do
  defexception [:token]

  def message(failure), do: "failed for " <> inspect(failure.token)
end

defmodule InspectMessage do
  alias InspectMessage.Failure
  alias InspectMessage.Money
  alias InspectMessage.Steps
  alias InspectMessage.Token

  # An error message shows a value with its struct's own inspector.
  def run do
    token = %Token{name: "a"}
    long = %Token{name: String.duplicate("long, ", 20)}

    puts(match(token))
    puts(match({:ok, [token]}))
    puts(match(%{name: token, id: 1}))
    puts(match([%Money{amount: 5}, %Money{amount: 7, currency: :eur}]))
    puts(match({long, [first: token, second: long]}))
    puts(clause({:error, token}))
    puts(boolean(token))
    puts(missing(%{public: "visible", value: token}))
    Enum.each([fn 1 -> "called" end, token], fn value -> puts(function(value)) end)
    puts(raised(token))
    puts(match({:ok, %Steps{steps: [1, 2]}}))
    :ok
  end

  defp puts(message) do
    IO.puts(message)
    IO.puts("hidden: #{not String.contains?(message, "hidden-marker")}")
  end

  defp match(value) do
    :none = value
    "none"
  rescue
    e in MatchError -> Exception.message(e)
  end

  defp clause(value) do
    with {:ok, _} <- value do
      "none"
    else
      :error -> "none"
    end
  rescue
    e in WithClauseError -> Exception.message(e)
  end

  defp boolean(value) do
    if value and true, do: "yes", else: "no"
  rescue
    e in BadBooleanError -> Exception.message(e)
  end

  defp missing(map) do
    Map.fetch!(map, :other)
    "none"
  rescue
    e in KeyError -> Exception.message(e)
  end

  defp function(value) do
    value.(1)
  rescue
    e in BadFunctionError -> Exception.message(e)
  end

  defp raised(token) do
    raise Failure, token: token
  rescue
    e in Failure -> Exception.message(e)
  end
end
