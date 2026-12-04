defmodule BinaryAtomContract do
  def main do
    seeded = "native_binary_atom_seed_É"
    IO.inspect(List.to_atom(String.to_charlist(seeded)) === :erlang.binary_to_existing_atom(seeded))

    maximum = :binary.copy("🍰", 255)
    over_limit = <<maximum::binary, "a">>
    prefix_254 = :binary.copy("a", 254)
    prefix_255 = :binary.copy("a", 255)
    suffix_1019 = :binary.copy("a", 1019)
    suffix_1020 = :binary.copy("a", 1020)
    cases = [
      {"", :utf8},
      {<<78, 0, 67>>, :utf8},
      {<<0xE9>>, :latin1},
      {"é", :unicode},
      {"e\u0301", :utf8},
      {<<0x10FFFF::utf8>>, :utf8},
      {maximum, :utf8},
      {over_limit, :utf8},
      {:binary.copy(<<0xE9>>, 255), :latin1},
      {:binary.copy(<<0xE9>>, 256), :latin1},
      {<<0xFF>>, :utf8},
      {<<0xC3>>, :unicode},
      {<<0xED, 0xA0, 0x80>>, :utf8},
      {<<prefix_254::binary, 0xFF>>, :utf8},
      {<<prefix_255::binary, 0xFF>>, :utf8},
      {<<0xFF, suffix_1019::binary>>, :utf8},
      {<<0xFF, suffix_1020::binary>>, :unicode},
      {<<0xFF>>, :invalid_encoding},
      {"ok", "utf8"},
      {[111, 107], :utf8},
      {<<1::1>>, :utf8},
      {:not_binary, :invalid_encoding},
      {unaligned("native_unaligned_atom_Δ"), :utf8}
    ]

    for {value, encoding} <- cases do
      observe(fn -> :erlang.binary_to_existing_atom(value, encoding) end)
      observe(fn -> :erlang.binary_to_atom(value, encoding) end)
      observe(fn -> :erlang.binary_to_existing_atom(value, encoding) end)
    end

    [value] = System.argv()
    observe(fn -> :erlang.binary_to_existing_atom(value) end)
    IO.inspect(:erlang.binary_to_atom(value) === String.to_existing_atom(value))
    IO.inspect(String.to_atom(value) === List.to_existing_atom(String.to_charlist(value)))
    observe(fn -> String.to_atom(<<0xFF>>) end)
    observe(fn -> String.to_existing_atom("native_binary_missing_中") end)
    maybe_binary =
      case value do
        "" -> value
        _ -> [111, 107]
      end

    observe(fn -> String.to_atom(maybe_binary) end)
    observe(fn -> apply(String, :to_atom, [[111, 107]]) end)
    observe(fn -> apply(String, :to_existing_atom, [[111, 107]]) end)
    IO.inspect(reason(fn -> :erlang.binary_to_atom(:not_binary) end))
    IO.inspect(reason(fn -> :erlang.binary_to_atom(over_limit) end))

    word = "native_finite_binary_atom_π"
    [atom] = :lists.map(&:erlang.binary_to_atom/1, String.split(word))
    IO.inspect(:erlang.binary_to_existing_atom(word) === atom)
  end

  def bare, do: :erlang.binary_to_atom("native_binary_bare_α")

  def actor do
    parent = self()
    name = "native_binary_actor_π"
    spawn(fn -> send(parent, {:created, :erlang.binary_to_atom(name)}) end)

    receive do
      {:created, atom} ->
        IO.inspect(Atom.to_string(atom))
        IO.inspect(List.to_existing_atom(String.to_charlist(name)) === atom)
    end
  end

  defp unaligned(bytes) do
    packed = <<1::1, bytes::binary, 0::7>>
    size = byte_size(bytes)
    <<_::1, value::binary-size(^size), _::7>> = packed
    value
  end

  defp observe(fun) do
    IO.puts(Atom.to_string(fun.()))
  rescue
    error in [ArgumentError, SystemLimitError, FunctionClauseError] ->
      IO.inspect({error.__struct__, Exception.message(error)})
  end

  defp reason(fun) do
    fun.()
  catch
    :error, reason -> reason
  end
end
