defmodule NativeCScalars do
  @compile {:no_warn_undefined, ExNative.FFI}

  alias ExNative.FFI
  @buffers "uint32_t exnative_fixture_bytes(const uint8_t* left, size_t len, uint32_t initial, uint8_t const *right, size_t right_len)"

  @array "int32_t exnative_fixture_array(int32_t const values[static 4], int32_t offset)"
  @open "struct exn_handle * exnative_fixture_open(int32_t)"
  @close "void exnative_fixture_close(struct exn_handle* handle)"
  @update "int32_t exnative_fixture_update(struct exn_handle* handle, int32_t increment)"
  @live "int32_t exnative_fixture_live(void)"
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
        scoped_handles()
      ["overflow"] -> FFI.call("int32_t exnative_fixture_i32(int32_t, int32_t)", [1099511627776, 1])
      ["null"] -> FFI.with_handle(@open, [-1], @close, fn _ -> IO.puts("invalid") end)
      ["array-overflow"] -> FFI.call(@window, [{17, {0, 0, 2147483648}, 1.0, 0}, 6])
      _ -> raise ArgumentError, "unknown scalar test"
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
    IO.puts(FFI.call(@array, [{-13, 0, 17, 9}, 7]))
  end

  defp scoped_handles do
    IO.puts(FFI.with_handle(@open, [42], @close, prepare_handle_callback()))
    IO.puts(FFI.call(@live, []))

    try do
      FFI.with_handle(@open, [17], @close, fn _ -> throw(:cleanup) end)
    catch
      :cleanup -> IO.puts(FFI.call(@live, []))
    end

    try do
      FFI.with_handle(@open, [19], @close, fn _ -> raise("callback failed") end)
    rescue
      RuntimeError -> IO.puts(FFI.call(@live, []))
    end
  end

  defp prepare_handle_callback do
    IO.puts(FFI.call(@live, []))
    fn handle -> increment_handle({handle, 7}) end
  end

  defp increment_handle({handle, increment}), do: FFI.call(@update, [handle, increment])

  def handle_result, do: FFI.call(@open, [42])
  def handle_escape, do: FFI.with_handle(@open, [0], @close, fn handle -> %{ptr: handle} end)
  def handle_throw, do: FFI.with_handle(@open, [0], @close, fn handle -> throw({:handle, handle}) end)
  def handle_release, do: FFI.with_handle(@open, [0], @close, fn handle -> FFI.call(@close, [handle]) end)
  def wrong_release, do: FFI.with_handle(@open, [0], "void close(struct other *)", fn _ -> :ok end)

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

  def wrong_array, do: FFI.call(@array, [{-13, 17, 9}, 7])
  def mutable_array, do: FFI.call("void mutate(int32_t data[4])", [{1, 2, 3, 4}])
  def unspecified_array, do: FFI.call("void read(const int32_t data[])", [{1, 2, 3, 4}])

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
