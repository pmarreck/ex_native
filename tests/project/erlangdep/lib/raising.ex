defmodule Overdrawn do
  defexception [:amount, message: "overdrawn"]
end

# message/1 returns a non-binary for some kinds, which Exception.message/1
# describes instead of returning.
defmodule OddMessage do
  defexception [:kind]

  @impl true
  def message(%{kind: :atom}), do: :not_a_string
  def message(%{kind: :number}), do: 42
  def message(%{kind: _}), do: "a string"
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
  def odd_message, do: raise(OddMessage, kind: :number)

  def odd_messages do
    for kind <- [:atom, :number, :text] do
      IO.inspect(Exception.message(%OddMessage{kind: kind}))
    end
  end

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

  # catch :error catches a raised exception struct as the struct itself and
  # a native error as its raw reason.
  def caught_error do
    IO.inspect(
      try do
        Keyword.fetch!([a: 1], :b)
      catch
        :error, reason -> reason
      end
    )

    IO.inspect(
      try do
        raise Overdrawn, amount: 3
      catch
        :error, reason -> reason
      end
    )

    Process.put(:caught_map, %{a: 1})
    IO.inspect(caught_mixed(Process.get(:caught_map)))
    Process.put(:caught_map, %{a: 1, b: 2})
    IO.inspect(caught_mixed(Process.get(:caught_map)))
  end

  defp caught_mixed(map) do
    try do
      {map.b, Keyword.fetch!([a: 1], :c)}
    catch
      :error, {:badkey, key, _map} -> {:badkey, key}
      :error, %KeyError{key: key} -> {:struct, key}
    end
  end

  # The body raises KeyError natively (a missing map field) and as a struct
  # (our Keyword.fetch!/2), so the binding takes either layout.
  def mixed_rescue do
    Process.put(:mixed_map, %{a: 1})
    native = mixed_key(Process.get(:mixed_map), :b)
    Process.put(:mixed_map, %{a: 1, b: 2})
    raised = mixed_key(Process.get(:mixed_map), :c)
    IO.inspect({native, raised})
  end

  defp mixed_key(map, key) do
    try do
      {map.b, Keyword.fetch!([a: 1], key)}
    rescue
      error in KeyError -> {error.key, Exception.message(error)}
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
