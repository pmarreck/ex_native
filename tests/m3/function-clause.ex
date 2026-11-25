defmodule NativeFunctionClauseRescue do
  def main do
    [mode, value] = System.argv()

    try do
      IO.puts(attempt(mode, value))
    rescue
      error in FunctionClauseError -> show(error)
    end
  end

  defp attempt("named", value), do: choose(value, :choice)
  defp attempt("quoted", value), do: __MODULE__."named choice"(value)
  defp attempt("builtin", value) do
    List.duplicate("value", String.to_integer(value))
    |> Enum.join(",")
  end

  defp choose("allowed", :choice), do: "accepted"

  def unquote(:"named choice")("allowed"), do: "quoted accepted"

  defp show(error) do
    IO.puts(inspect(error))
    IO.puts(Exception.message(error))
    IO.puts(error.arity)
  end
end
