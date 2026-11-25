defmodule NativeCScalars do
  @compile {:no_warn_undefined, ExNative.FFI}

  alias ExNative.FFI

  def main do
    case System.argv() do
      [] -> print_scalars()
      ["overflow"] -> FFI.call("int32_t exnative_fixture_i32(int32_t, int32_t)", [1099511627776, 1])
    end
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

  def conflict do
    FFI.call("int32_t exnative_fixture_i32(int32_t, int32_t)", [1, 2])
    FFI.call("uint32_t exnative_fixture_i32(int32_t, int32_t)", [1, 2])
  end

  def pointer, do: FFI.call("void * exnative_unknown(void)", [])
  def unused, do: FFI.call("int exnative_unreachable_symbol(void)", [])
end
