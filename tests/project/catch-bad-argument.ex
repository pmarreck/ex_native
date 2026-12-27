defmodule CatchBadArgument do
  # A catch takes the error of each built-in that rejects its arguments, with
  # the reason that Erlang gives.
  def run do
    IO.inspect(ignored("x"))
    IO.inspect(anything("x"))
    IO.inspect(named("x"))
    IO.inspect(both("x"))
    IO.inspect(both("12"))
    IO.inspect(nested("x"))
    IO.inspect(rescued("x"))
    IO.inspect(reason(fn -> String.to_integer("1", 99 + none()) end))
    IO.inspect(reason(fn -> List.to_integer(empty()) end))
    IO.inspect(reason(fn -> Integer.to_string(5, 99 + none()) end))
    IO.inspect(reason(fn -> Integer.to_charlist(5, 99 + none()) end))
    IO.inspect(reason(fn -> hd(empty()) end))
    IO.inspect(reason(fn -> tl(empty()) end))
    IO.inspect(reason(fn -> String.to_existing_atom("no such " <> text()) end))
    IO.inspect(reason(fn -> :binary.copy("a", none() - 1) end))
    IO.inspect(reason(fn -> elem({1, 2}, 5 + none()) end))
    IO.inspect(reason(fn -> <<text()::binary-size(5 + none())>> end))
    IO.inspect(reason(fn -> :erlang.list_to_binary([300 + none()]) end))
    IO.inspect(reason(fn -> is_function(one(), none() - 1) end))
    IO.inspect(reason(fn -> is_function(one(), word(none())) end))
    IO.inspect(reason(fn -> raise ArgumentError, text() end))
    IO.inspect(message(fn -> Integer.to_string(5, 99 + none()) end))
    IO.inspect(message(fn -> String.to_integer("1", 99 + none()) end))
    IO.inspect(message(fn -> is_function(one(), none() - 1) end))
    IO.inspect(message(fn -> is_function(one(), word(none())) end))
  end

  def ignored(text) do
    String.to_integer(text)
  catch
    :error, _ -> :caught
  end

  def anything(text) do
    String.to_integer(text)
  catch
    _, _ -> :caught
  end

  def named(text) do
    String.to_integer(text)
  catch
    :error, :badarg -> :caught
  end

  def both(text) do
    String.to_integer(text)
  catch
    kind, reason -> {kind, reason}
  end

  # The inner catch has no clause for the error, and the outer one takes it.
  def nested(text) do
    thrown(text)
  catch
    :error, reason -> {:outer, reason}
  end

  def thrown(text) do
    {:ok, String.to_integer(text)}
  catch
    :throw, value -> value
  end

  def rescued(text) do
    String.to_integer(text)
  rescue
    ErlangError -> :erlang
    ArgumentError -> :argument
  end

  defp reason(fun) do
    fun.()
  catch
    :error, reason -> reason
  end

  defp message(fun) do
    fun.()
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp one, do: fn a -> a end
  defp word(0), do: :two
  defp word(number), do: number
  defp none, do: map_size(Map.new([]))
  defp empty, do: Map.keys(Map.new([]))
  defp text, do: if(none() == 0, do: "x", else: "1")
end
