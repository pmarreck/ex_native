defmodule NativeCScalars do
  @compile {:no_warn_undefined, ExNative.FFI}

  alias ExNative.FFI
  @buffers "uint32_t exnative_fixture_bytes(const uint8_t* left, size_t len, uint32_t initial, uint8_t const *right, size_t right_len)"

  @pair "struct exn_pair { double weight; uint64_t index; }; struct exn_pair exnative_fixture_pair(struct exn_pair input)"
  @window """
  struct exn_window {
    uint32_t id;
    int32_t samples[3];
    float scale;
    uint64_t mask;
  };
  struct exn_window exnative_fixture_window(struct exn_window input, uint32_t offset);
  """

  def main do
    case System.argv() do
      [] ->
        print_scalars()
        print_buffers()
        print_records()
      ["overflow"] -> FFI.call("int32_t exnative_fixture_i32(int32_t, int32_t)", [1099511627776, 1])
      ["array-overflow"] -> FFI.call(@window, [{17, {0, 0, 2147483648}, 1.0, 0}, 6])
    end
  end

  defp print_buffers do
    bytes = for number <- 0..255, into: <<>>, do: <<number>>
    <<_::1, view::binary-size(3), _::1>> = <<1::1, 17, 0, 255, 1::1>>
    IO.puts(FFI.call(@buffers, [bytes, 7, view]))
    IO.puts(FFI.call(@buffers, [<<>>, 5, <<>>]))
    IO.puts(add_from_c(4, 0))
  end

  defp add_from_c(0, total), do: total
  defp add_from_c(count, total) do
    add_more_from_c(count - 1, total + FFI.call(@buffers, [<<17>>, 0, <<>>]))
  end

  defp add_more_from_c(0, total), do: total
  defp add_more_from_c(count, total) do
    add_from_c(count - 1, total + FFI.call(@buffers, [<<17>>, 0, <<>>]))
  end

  defp print_scalars do
    IO.puts(FFI.call("extern int32_t exnative_fixture_i32(int32_t value, int32_t offset);", [-2147483648, 17]))
    IO.puts(FFI.call("int64_t exnative_fixture_i64(int64_t)", [-9223372036854775808]))
    IO.puts(FFI.call("uint32_t exnative_fixture_u32(uint32_t)", [4294967295]))
    IO.puts(FFI.call("uint64_t exnative_fixture_u64(uint64_t)", [18446744073709551615]))
    IO.puts(FFI.call("float exnative_fixture_float(float)", [-1.25]))
    IO.puts(FFI.call("double exnative_fixture_double(double)", [-6.25]))
    nil = FFI.call("void exnative_fixture_store(int32_t)", [93])
    IO.puts(FFI.call("int32_t exnative_fixture_load(void)", []))
  end

  defp print_records do
    {weight, index} = FFI.call(@pair, [{-1.25, 18446744073709551615}])
    IO.puts(weight)
    IO.puts(index)
    input = {17, {-2147483647, -7, 2147483647}, 1.0, 0}
    {id, {first, second, third}, scale, mask} = FFI.call(@window, [input, 6])
    IO.puts(id)
    IO.puts(first)
    IO.puts(second)
    IO.puts(third)
    IO.puts(scale)
    IO.puts(mask)
  end

  def conflicting_records do
    FFI.call(@pair, [{1.0, 2}])
    FFI.call("struct exn_pair { double weight; uint32_t index; }; void different(struct exn_pair)", [{1.0, 3}])
  end

  def flexible_array do
    FFI.call("struct exn_array { int32_t elements[]; }; void consume(struct exn_array)", [{{1, 2}}])
  end

  def wrong_record do
    FFI.call(@window, [{17, {1, 2}, 1.0, 0}, 6])
  end

  def conflict do
    FFI.call("int32_t exnative_fixture_i32(int32_t, int32_t)", [1, 2])
    FFI.call("uint32_t exnative_fixture_i32(int32_t, int32_t)", [1, 2])
  end

  def pointer, do: FFI.call("void * exnative_unknown(void)", [])
  def missing_length, do: FFI.call("int verify(const uint8_t *bytes)", [<<>>])
  def wrong_length, do: FFI.call("int verify(const uint8_t *bytes, unsigned length)", [<<>>])
  def mutable_pointer, do: FFI.call("int verify(uint8_t *bytes, size_t length)", [<<>>])
  def wrong_binary, do: FFI.call(@buffers, [1, 2, <<>>])
  def unused, do: FFI.call("int exnative_unreachable_symbol(void)", [])
end
