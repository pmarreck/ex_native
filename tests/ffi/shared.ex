defmodule NativeSharedLibrary do
  @compile {:no_warn_undefined, ExNative.FFI}
  alias ExNative.FFI

  @adjust "int32_t shared_adjust(int32_t value)"
  @stats "struct shared_stats { double weight; int64_t count; }; struct shared_stats shared_record(struct shared_stats input)"

  def main do
    case System.argv() do
      ["missing", library] ->
        FFI.call_shared(library, @adjust, [10])

      ["symbol", library] ->
        FFI.call_shared(library, "int32_t no_such_function(void)", [])

      ["nul"] ->
        FFI.call_shared(<<"bad", 0, "library">>, @adjust, [10])

      [first, second] ->
        IO.puts(FFI.call_shared(observe("library", first), @adjust, [observe("value", 10)]))
        IO.puts(FFI.call_shared(first, @adjust, [10]))
        IO.puts(FFI.call_shared(second, @adjust, [10]))
        IO.puts(FFI.call_shared(first, @adjust, [10]))
        {weight, count} = FFI.call_shared(first, @stats, [{1.25, 7}])
        IO.puts(weight)
        IO.puts(count)
        result = FFI.call_shared(first, "int32_t shared_callback(int32_t (*cb)(void*, int32_t), void*, int32_t)", [
          fn value -> value + count end,
          10
        ])
        IO.puts(result)

      _ ->
        raise ArgumentError, "expected two library paths or a shared library test"
    end
  end

  def bad_path, do: FFI.call_shared(:invalid, @adjust, [10])

  defp observe(label, value) do
    IO.puts(label)
    value
  end
end
