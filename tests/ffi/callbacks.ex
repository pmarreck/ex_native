defmodule NativeCCallback do
  @compile {:no_warn_undefined, ExNative.FFI}
  alias ExNative.FFI

  @fold "int64_t exnative_fixture_fold(int32_t count, int64_t (*callback)(void* context, int32_t, uint64_t), void* context, int32_t start)"
  @attempts "int32_t exnative_fixture_callback_attempts(void)"
  @thread "int64_t exnative_fixture_callback_thread(int64_t (*callback)(void*, int32_t, uint64_t), void*)"
  @scope "int64_t exnative_fixture_callback_scope(int64_t (*callback)(void*, int32_t, uint64_t), void*)"
  @reenter "int64_t exnative_fixture_callback_reenter(void)"

  def main do
    case System.argv() do
      [] -> normal()
      ["raise"] -> raises()
      ["throw"] -> throws()
      ["exit"] -> exits()
      ["thread"] -> wrong_thread()
      ["reentry"] -> reentry()
      ["overflow"] -> overflow()
      _ -> raise ArgumentError, "unknown callback test"
    end
  end

  defp normal do
    IO.puts(FFI.call(@fold, [3, make_callback(7), -2]))
    nil = FFI.call("void exnative_fixture_callback_void(void (*cb)(void*), void*)", [
      fn -> IO.puts("void callback") end
    ])
    IO.puts(FFI.call("double exnative_fixture_callback_float(double (*cb)(void*, float, double), void*)", [
      fn left, right -> left + right + 0.5 end
    ]))
  end

  defp make_callback(bias) do
    IO.puts("callback factory")
    fn value, large ->
      IO.puts(value)
      value + bias + (large - 18_446_744_073_709_551_611)
    end
  end

  defp raises do
    try do
      FFI.call(@fold, [3, fn value, _ ->
        IO.puts(value)
        if value == 1, do: raise("raised by callback"), else: value
      end, 0])
    rescue
      error in RuntimeError -> IO.puts(error.message)
    end
    IO.puts(FFI.call(@attempts, []))
  end

  defp throws do
    try do
      FFI.call(@fold, [3, fn value, _ ->
        IO.puts(value)
        if value == 1, do: throw(:callback_failed), else: value
      end, 0])
    catch
      :callback_failed -> IO.puts("caught callback")
    end
    IO.puts(FFI.call(@attempts, []))
  end

  defp exits do
    try do
      FFI.call(@fold, [3, fn value, _ ->
        IO.puts(value)
        if value == 1, do: exit({:shutdown, 7}), else: value
      end, 0])
    catch
      :exit, {:shutdown, status} -> IO.puts(status)
    end
    IO.puts(FFI.call(@attempts, []))
  end

  defp wrong_thread do
    FFI.call(@thread, [fn value, _ -> IO.puts("unexpected"); value end])
  end

  defp reentry do
    FFI.call(@scope, [fn _, _ ->
      IO.puts("entered callback")
      FFI.call(@reenter, [])
    end])
  end

  defp overflow do
    FFI.call(@fold, [3, fn value, _ ->
      IO.puts(value)
      18_446_744_073_709_551_615
    end, 0])
  end

  def bad_arity, do: FFI.call(@fold, [3, fn value -> value end, 0])
  def bad_result, do: FFI.call(@fold, [3, fn _, _ -> :invalid end, 0])
  def missing_context do
    FFI.call("int64_t unused_callback(int64_t (*cb)(void*, int32_t, uint64_t))", [fn value, _ -> value end])
  end
end
