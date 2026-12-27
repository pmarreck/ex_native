defmodule CatchLibraryException do
  # A catch takes the exceptions that library functions raise, as values.
  def run do
    show(fn -> String.trim(text(), "") end)
    show(fn -> String.trim_leading(text(), "") end)
    show(fn -> String.trim_trailing(text(), "") end)
    show(fn -> Integer.parse("12", 99 + none()) end)
    show(fn -> Range.new(1, 5, none()) end)
    show(fn -> 1..5//none() end)
    show(fn -> Enum.min(empty()) end)
    show(fn -> Enum.max(empty()) end)
    show(fn -> Enum.reduce(empty(), fn a, b -> a + b end) end)
    show(fn -> List.first!(empty()) end)
    show(fn -> List.last!(empty()) end)
    show(fn -> raise ArgumentError, text() end)
    # Not exceptions of a library: a raw reason, a throw and an exit.
    show(fn -> String.to_integer(text()) end)
    show(fn -> throw({:value, none()}) end)
    show(fn -> exit({:reason, none()}) end)
    show(fn -> Enum.max([none(), 3]) end)
    IO.inspect(module(fn -> Enum.max(empty()) end))
    IO.inspect(module(fn -> String.trim(text(), "") end))
    IO.inspect(nested(fn -> Enum.max(empty()) end))
    IO.inspect(nested(fn -> throw(:value) end))
    IO.inspect(first(fn -> Enum.max(empty()) end))
    IO.inspect(first(fn -> String.trim(text(), "") end))
    IO.inspect(first(fn -> String.to_integer(text()) end))
    IO.inspect(erlang(fn -> String.trim(text(), "") end))
    IO.inspect(erlang(fn -> String.to_integer(text()) end))
  end

  defp show(fun) do
    IO.inspect(ignored(fun))
    IO.inspect(both(fun))
  end

  defp ignored(fun) do
    fun.()
    :none
  catch
    _, _ -> :caught
  end

  defp both(fun) do
    fun.()
    :none
  catch
    kind, reason -> {kind, reason}
  end

  defp module(fun) do
    fun.()
    :none
  catch
    :error, %module{message: message} -> {module, message}
  end

  # The inner catch has no clause for an error, and the outer one takes it.
  defp nested(fun) do
    inner(fun)
  catch
    :error, reason -> {:outer, reason}
  end

  defp inner(fun) do
    fun.()
    :none
  catch
    :throw, value -> {:inner, value}
  end

  # A rescue comes before a catch, and leaves the other errors to it.
  defp first(fun) do
    fun.()
    :none
  rescue
    error in Enum.EmptyError -> {:rescued, error.message}
  catch
    :error, reason -> {:caught, reason}
  end

  # Only a raw reason is an ErlangError.
  defp erlang(fun) do
    fun.()
    :none
  rescue
    ErlangError -> :erlang
  catch
    :error, reason -> {:caught, reason}
  end

  defp none, do: map_size(Map.new([]))
  defp empty, do: Map.keys(Map.new([]))
  defp text, do: if(none() == 0, do: "x", else: "1")
end
