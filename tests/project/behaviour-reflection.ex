defprotocol NumberCheck do
  def check(value)
end

defimpl NumberCheck, for: Integer do
  def check(n), do: n
end

defmodule OwnError do
  defexception [:message]
end

defmodule Attributes do
  def read(module) do
    for {:behaviour, values} <- module.__info__(:attributes), do: values
  rescue
    UndefinedFunctionError -> :undef
  end
end

defmodule Reflection do
  @protocol Attributes.read(NumberCheck)
  @impls Attributes.read(NumberCheck.Integer)
  @exception Attributes.read(OwnError)
  @builtin Attributes.read(Enumerable)
  @erlang Attributes.read(:lists)
  @timer Attributes.read(:timer)
  @exports {function_exported?(Attributes, :__info__, 1),
            function_exported?(Attributes, :module_info, 0),
            function_exported?(Attributes, :module_info, 1),
            function_exported?(:lists, :__info__, 1)}
  def main do
    IO.inspect({@protocol, @impls, @exception, @builtin, @erlang, @timer})
    IO.inspect(@exports)
  end
end
