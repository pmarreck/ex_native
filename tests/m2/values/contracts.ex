defmodule ContractValues do
  @spec main() :: atom()
  def main do
    IO.puts(read({"contract", [4, :nil]}))
    IO.puts(map_size(typed_map(%{"items" => [11, 12]})))
    IO.puts(map_size(empty_map()))
  end

  @spec read({String.t(), [number() | atom()]}) :: binary()
  defp read(tuple), do: elem(tuple, 0)

  def bad_argument, do: IO.puts(expects_integer("wrong"))
  def bad_result, do: IO.puts(wrong_result())

  @spec unsupported() :: reference()
  def unsupported, do: :unverified

  @spec expects_integer(integer()) :: binary()
  defp expects_integer(_value), do: "accepted"

  @spec wrong_result() :: integer()
  defp wrong_result, do: :wrong

  def bad_nested, do: IO.puts(read({"wrong", [4, "text"]}))

  @spec overloaded(integer()) :: atom()
  @spec overloaded(binary()) :: atom()
  defp overloaded(_value), do: :ok

  def overload_entry, do: overloaded(0)

  @spec typed_map(%{optional(String.t()) => [integer()]}) :: map()
  defp typed_map(map), do: map

  @spec empty_map() :: %{}
  defp empty_map, do: %{}

  def bad_map, do: map_size(typed_map(%{"items" => [1.0]}))

  def unresolved, do: dispatch(List.first(System.argv(), :fallback))

  @spec dispatch(term()) :: term()
  defp dispatch(module), do: module.read(:item)
end
