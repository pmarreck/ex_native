defmodule Overdrawn do
  defexception [:amount, message: "overdrawn"]
end

defmodule Point do
  @enforce_keys [:x]
  defstruct [:x, y: 0]
end

# Structs and exceptions built from literal fields, exceptions raised with
# erlang:error/1, and the KeyError hints of Elixir's top-level report. Values
# that Elixir's type checker would flag pass through the process dictionary.
defmodule Raising do
  def built do
    IO.inspect(struct!(Point, x: 1))
    IO.inspect(struct!(Point, y: 2, x: 3))
    IO.inspect(Overdrawn.exception(amount: 5))
  end

  def missing_key, do: Keyword.fetch!([a: 1], :b)
  def near_keyword, do: Keyword.fetch!([apple: 1, apply: 2, banana: 3], :appel)
  def near_map do
    Process.put(:fixture_map, %{apple: 1, maple: 2})
    field(Process.get(:fixture_map))
  end

  def overdrawn, do: raise(Overdrawn, amount: 5)
  def overdrawn_message, do: raise(Overdrawn, "custom")
  def overdrawn_struct, do: raise(%Overdrawn{amount: 9})
  def keyword_match do
    Process.put(:fixture_key, :a)
    matched(Process.get(:fixture_key))
  end

  def map_reason do
    :erlang.error(%{__struct__: Overdrawn, __exception__: true, amount: 3, message: "m"})
  end

  # Rescue binds raised structs as they were raised.
  def rescues do
    IO.inspect(rescue_key())
    IO.inspect(rescue_overdrawn())
    IO.inspect(rescue_any())
    IO.inspect(rescue_unbound())
    IO.puts(rescue_message())
    IO.inspect(rescue_struct())
  end

  def caught_error do
    try do
      Keyword.fetch!([a: 1], :b)
    catch
      :error, reason -> reason
    end
  end

  def mixed_rescue do
    Process.put(:mixed_map, %{a: 1})
    map = Process.get(:mixed_map)

    try do
      {map.b, Keyword.fetch!([a: 1], :b)}
    rescue
      error in KeyError -> error.key
    end
  end

  defp rescue_key do
    try do
      Keyword.fetch!([a: 1], :b)
    rescue
      error in KeyError -> {error.key, error.term}
    end
  end

  defp rescue_overdrawn do
    try do
      raise Overdrawn, amount: 7
    rescue
      error in Overdrawn -> error.amount
    end
  end

  defp rescue_any do
    try do
      raise Overdrawn, "custom"
    rescue
      error -> error
    end
  end

  defp rescue_unbound do
    try do
      raise Overdrawn, amount: 1
    rescue
      Overdrawn -> :caught
    end
  end

  defp rescue_message do
    try do
      raise Overdrawn, amount: 7
    rescue
      error in Overdrawn -> Exception.message(error)
    end
  end

  defp rescue_struct do
    try do
      raise %Overdrawn{amount: 4}
    rescue
      error in Overdrawn -> {error.amount, Exception.message(error)}
    end
  end

  defp field(map), do: map.appel
  defp matched(key), do: ({:ok, _} = lookup(key))
  def lookup(:ok), do: {:ok, 1}
  def lookup(key), do: {:error, [{key, 1}, {:b, 2}]}
end
