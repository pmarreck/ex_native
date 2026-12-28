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

  def signed_main do
    IO.puts(nonnegative(0))
    IO.puts(positive(1))
    IO.puts(negative(-9223372036854775809))
    IO.puts(nonnegative(String.to_integer(List.first(System.argv(), "0"))))
  rescue
    FunctionClauseError -> IO.puts("negative argument")
  end

  @spec nonnegative(non_neg_integer()) :: non_neg_integer()
  defp nonnegative(value) when value >= 0, do: value

  @spec positive(pos_integer()) :: pos_integer()
  defp positive(value), do: value

  @spec negative(neg_integer()) :: neg_integer()
  defp negative(value), do: value

  @spec nested_signed({[non_neg_integer()]}) :: atom()
  defp nested_signed(_value), do: :ok

  @spec invalid_sign_result() :: non_neg_integer()
  def invalid_sign_result, do: -1

  def cached_sign_violation do
    positive(1)
    positive(0)
  end

  def nested_sign_violation, do: nested_signed({[1, -1]})

  @spec branch_sign_violation() :: non_neg_integer()
  def branch_sign_violation do
    if System.argv() === [], do: 1, else: -1
  end

  @spec assignment_sign_violation() :: non_neg_integer()
  def assignment_sign_violation, do: (_value = -1)

  @spec case_sign_violation() :: non_neg_integer()
  def case_sign_violation do
    case -1 do
      value -> value
    end
  end

  @spec cleanup_sign_violation() :: non_neg_integer()
  def cleanup_sign_violation do
    try do
      -1
    after
      :ok
    end
  end

  @spec rescued_sign_violation() :: non_neg_integer()
  def rescued_sign_violation do
    try do
      -1
    rescue
      _ -> 1
    end
  end

  @spec comprehension_sign_violation() :: [non_neg_integer()]
  def comprehension_sign_violation, do: for(_ <- [0], do: -1)

  @spec unary_sign_violation() :: non_neg_integer()
  def unary_sign_violation, do: -(1)

  @spec unary_zero_violation() :: pos_integer()
  def unary_zero_violation, do: +(0)

  def unchecked_sign do
    value = String.to_integer(List.first(System.argv(), "-1"))
    IO.puts(positive(value))
    IO.puts(positive(value) * 2)
    IO.puts(positive(abs(-1)))
  end

  @spec modules([module | {atom, module()}]) :: [module() | {atom(), module()}]
  defp modules(items), do: items

  def module_main do
    IO.inspect(modules([String, :not_loaded, {:otp, :lists}]))
  end

  def bad_module, do: modules([{:otp, "lists"}])

  @spec bad_module_result() :: module()
  def bad_module_result, do: 7
end
