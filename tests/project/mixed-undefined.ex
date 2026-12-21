defmodule Example do
  def echo(value), do: value
end

defmodule MixedUndefined do
  def run do
    for mode <- [:message, :default, :fields, :call, :local, :private, :quoted, :atom] do
      IO.inspect({mode, check(mode)})
    end
    :ok
  end

  defp check(mode) do
    case mode do
      :message -> :erlang.error(%UndefinedFunctionError{message: "custom"})
      :default -> :erlang.error(%UndefinedFunctionError{})
      :fields -> :erlang.error(%UndefinedFunctionError{module: :missing_example, function: :hello, arity: 2})
      :call -> :Example.echo(1)
      :local -> :erlang.error(%UndefinedFunctionError{function: :f, arity: 2, reason: :"undefined local"})
      :private -> :erlang.error(%UndefinedFunctionError{module: Example, function: :run, arity: 0, reason: :"function not exported"})
      :quoted -> :erlang.error(%UndefinedFunctionError{module: :other, function: :"odd name", arity: 3})
      _ -> :erlang.error(:undef)
    end
  rescue
    e in UndefinedFunctionError -> {e.module, e.function, e.arity, e.message, e.reason, Exception.message(e)}
  end
end
