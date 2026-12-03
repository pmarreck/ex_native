defmodule ErlangBinaryBasics do
  def main do
    IO.inspect(:binary.at(<<0, 9, 255>>, 1))
    IO.inspect(:binary.first(<<0, 9, 255>>))
    IO.inspect(:binary.last(<<0, 9, 255>>))
    # Reach both explicit arities directly before their delegating wrappers.
    IO.inspect(:binary.encode_hex(<<0, 9, 255>>, :lowercase))
    IO.inspect(:binary.encode_hex(<<0, 9, 255>>))
    IO.inspect(:binary.decode_hex("012aFF"))
    IO.inspect(:binary.encode_unsigned(0x40_0000_0000_0000_0000_0000_0055, :little))
    IO.inspect(:binary.encode_unsigned(0))
    IO.inspect(:binary.decode_unsigned(<<1, 0, 5>>, :little))
    IO.inspect(:binary.decode_unsigned(<<1, 0>>))
    IO.inspect(:binary.join(["abc", "", "def"], "::"))
    IO.inspect(:binary.join([], ":"))
    IO.inspect(decode_error("0g"))
    IO.inspect(decode_error("0"))
    IO.inspect(partial_byte_error(<<255::9>>))
    IO.inspect(partial_byte_error(<<255::15>>))
    IO.inspect(partial_byte_error(<<255::17>>))
    IO.inspect(partial_byte_rescue(<<255::9>>))
    IO.inspect(:binary.part("erlang", 2, 2))
    IO.inspect(:binary.part("erlang", {3, -2}))
    IO.inspect(:binary.part("erlang", 6, 0))
    IO.inspect(:binary.bin_to_list(<<0, 255>>))
    IO.inspect(:binary.bin_to_list(<<0, 2, 3, 4>>, 1, 3))
    IO.inspect(:binary.bin_to_list(<<0, 2, 3, 4>>, {3, -2}))
    IO.inspect(:binary.longest_common_prefix(["erlang", "ergonomy", "erosion"]))
    IO.inspect(:binary.longest_common_suffix(["erlang", "fang", "bang"]))
    IO.inspect(:binary.longest_common_suffix(["entire"]))
    IO.inspect(common_error())
    IO.inspect(:binary.match("abcde", ["cd", "bc", "bcde"], [{:scope, {0, 5}}]))
    IO.inspect(:binary.match("abcde", ["cd", "bc", "bcde"]))
    IO.inspect(:binary.match("abcde", "x"))
    IO.inspect(:binary.matches("ababa", ["aba", "ba"], [{:scope, {5, -5}}]))
    IO.inspect(:binary.matches("ababa", ["aba", "ba"]))
    IO.inspect(:binary.matches("ababa", "x"))
    IO.inspect(:binary.split("banana", "a", [{:scope, {2, 3}}]))
    IO.inspect(:binary.split("banana", "a"))
    IO.inspect(:binary.split(":a::b:", ":", [:global]))
    IO.inspect(:binary.split(":a::b:", ":", [:global, :trim]))
    IO.inspect(:binary.split(":a::b:", ":", [:global, :trim_all]))
    IO.inspect(:binary.split("", ":", [:trim]))
  end

  defp decode_error(binary) do
    try do
      :binary.decode_hex(binary)
    catch
      :error, :badarg -> :badarg
    end
  end

  defp common_error do
    try do
      :binary.longest_common_prefix([])
    catch
      :error, :badarg -> :badarg
    end
  end

  defp partial_byte_error(bits) do
    try do
      _decoded = :binary.decode_hex(bits)
      :unexpected_decode
    catch
      :error, {:badmatch, ^bits} -> :badmatch
      :error, :badarg -> :badarg
    end
  end

  defp partial_byte_rescue(bits) do
    try do
      _decoded = :binary.decode_hex(bits)
      false
    rescue
      error in MatchError -> error.term === bits
    end
  end
end
