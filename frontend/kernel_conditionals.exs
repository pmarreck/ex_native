defmodule ExNative.Frontend.KernelConditionals do
  @moduledoc false

  defmacro if(condition, options) do
    {affirmative, negative} = branches(options)
    branch(condition, affirmative, negative)
  end

  defmacro unless(condition, options) do
    {affirmative, negative} = branches(options)
    branch(condition, negative, affirmative)
  end

  defmacro left and right do
    case __CALLER__.context do
      :guard -> quote do: :erlang.andalso(unquote(left), unquote(right))
      _ -> strict(left, right, :and, false)
    end
  end

  defmacro left or right do
    case __CALLER__.context do
      :guard -> quote do: :erlang.orelse(unquote(left), unquote(right))
      _ -> strict(left, right, :or, true)
    end
  end

  defp strict(left, right, operator, short) do
    quote generated: true do
      case unquote(left) do
        unquote(short) -> unquote(short)
        unquote(!short) -> unquote(right)
        invalid -> :erlang.error({:badbool, unquote(operator), invalid})
      end
    end
  end

  defp branches(options) do
    with {:ok, affirmative} <- Keyword.fetch(options, :do),
         {negative, []} <- Keyword.pop(Keyword.delete(options, :do), :else) do
      {affirmative, negative}
    else
      _ -> raise ArgumentError, "expected a do block and an optional else block"
    end
  end

  defp branch(condition, truthy, falsy) do
    quote do
      case unquote(condition) do
        value when :erlang.orelse(:erlang."=:="(value, false), :erlang."=:="(value, nil)) ->
          unquote(falsy)

        _ ->
          unquote(truthy)
      end
    end
  end
end
