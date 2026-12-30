defmodule NativeStaticApplyContract do
  def main do
    IO.inspect(:erlang.apply(__MODULE__, :increment, [41]))
    IO.inspect(Kernel.apply(__MODULE__, :format_pair, [7, "ready"]))
    # Retain positional types when a mixed argument list crosses a call.
    IO.inspect(forward([1, "x"]))
    IO.inspect(forward(["x", 1]))
    IO.inspect(for count <- [1, 2, 3], do: dispatch(__MODULE__, :choose, args(count)))
    IO.inspect(dispatch(__MODULE__, :increment, :invalid))
    IO.inspect(dispatch(__MODULE__, :increment, [1 | :invalid]))
    {elapsed, value} = :timer.tc(__MODULE__, :increment, [41], :microsecond)
    IO.inspect({elapsed >= 0, value})
    # A module selected at run time dispatches among the compiled definitions.
    # The compiler's own modules, loaded where it compiles the program, are no
    # more available to the program than any other missing module.
    names = [
      "Elixir.NativeStaticApplyContract",
      "Elixir.Enum",
      "erlang",
      "maps",
      "lists",
      "exnative_bif",
      "native_missing_atom",
      "Elixir.erlang",
      "Elixir.NoSuchNativeApplyModule",
      "Elixir.ExNative.Frontend.Stdlib",
      "Elixir.ExNative.Std.Integer"
    ]
    IO.inspect(Enum.map(names, &runtime_increment/1))
  end

  def increment(value), do: value + 1
  # A runtime module with a runtime argument list cannot be resolved.
  def unresolved do
    [name | extra] = System.argv()
    target = List.to_existing_atom(String.to_charlist(name))
    :erlang.apply(target, :increment, [41 | extra])
  end

  def format_pair(number, word), do: {number, word}
  defp forward(args), do: apply(__MODULE__, :format_pair, args)
  def choose(a), do: a
  def choose(a, b), do: {a, b}

  defp args(size), do: :lists.duplicate(size, 7)

  defp runtime_increment(name) do
    :erlang.apply(String.to_atom(name), :increment, [41])
  rescue
    error in UndefinedFunctionError ->
      {:undefined, error.module, error.function, error.arity, Exception.message(error)}
  end

  defp dispatch(module, function, args) do
    :erlang.apply(module, function, args)
  rescue
    UndefinedFunctionError -> :missing_arity
    error in ArgumentError -> Exception.message(error)
  end
end
