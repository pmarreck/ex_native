defmodule NoReturnContracts do
  # Contracts of functions that never return. Those from `returns` on are wrong.
  def main do
    IO.puts(caught(fn -> stop("raised") end))
    IO.puts(caught(fn -> stop_through("called") end))
    IO.puts(caught(fn -> count_down(100_000) end))
    IO.puts(caught(fn -> ping(5) end))
    IO.puts(caught(fn -> either("text") end))
    IO.puts(either("nothing"))
    IO.puts(caught(fn -> number() end))
    IO.puts(caught(fn -> repeated(3) end))
    IO.puts(caught(fn -> relies_on_repeated() end))
  end

  defp caught(fun) do
    fun.()
    "returned"
  rescue
    error in RuntimeError -> "caught " <> Exception.message(error)
  end

  @spec stop(binary()) :: no_return()
  defp stop(reason), do: raise(reason)

  @spec stop_through(binary()) :: no_return()
  defp stop_through(reason) do
    if byte_size(reason) > 100, do: stop("long"), else: stop(reason)
  end

  # Its only ways out are a raise and a call of itself.
  @spec count_down(integer()) :: no_return()
  defp count_down(0), do: raise("done")
  defp count_down(count), do: count_down(count - 1)

  @spec ping(integer()) :: no_return()
  defp ping(0), do: raise("ping")
  defp ping(count), do: pong(count - 1)

  @spec pong(integer()) :: no_return()
  defp pong(0), do: raise("pong")
  defp pong(count), do: ping(count - 1)

  @spec either(binary()) :: atom() | no_return()
  defp either("nothing"), do: nil
  defp either(text), do: raise(text)

  @spec number() :: integer()
  defp number, do: raise("no number")

  # A union without any other member is no_return() too.
  @spec repeated(integer()) :: no_return() | no_return()
  defp repeated(0), do: raise("repeated")
  defp repeated(count), do: repeated(count - 1)

  @spec relies_on_repeated() :: no_return() | (no_return() | no_return())
  defp relies_on_repeated, do: repeated(1)

  def returns, do: IO.puts(returned())

  @spec returned() :: no_return()
  defp returned, do: :ok

  def sometimes, do: IO.puts(sometimes(length(System.argv())))

  @spec sometimes(integer()) :: no_return()
  defp sometimes(0), do: raise("none")
  defp sometimes(count) when count > 5, do: sometimes(count - 1)
  defp sometimes(_count), do: :some

  def argument, do: IO.puts(impossible(:value))

  @spec impossible(no_return()) :: atom()
  defp impossible(_value), do: :ok

  def other_member, do: IO.puts(union("text"))

  @spec union(binary()) :: atom() | no_return()
  defp union("raise"), do: raise("text")
  defp union(text), do: text

  def repeated_returns, do: IO.puts(repeated_return(length(System.argv())))

  @spec repeated_return(integer()) :: no_return() | no_return()
  defp repeated_return(0), do: :done
  defp repeated_return(count), do: repeated_return(count - 1)
end
