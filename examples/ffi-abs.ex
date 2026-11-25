defmodule ExNativeCAbs do
  @compile {:no_warn_undefined, ExNative.FFI}

  def main do
    IO.puts(ExNative.FFI.call("int abs(int value);", [-42]))
  end
end
