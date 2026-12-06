defmodule NativeAccessPlainStruct do
  defstruct [:a]
end

defmodule NativeAccessStructRejected do
  # Access serves a struct through its module's own get_and_update/3, which
  # this struct does not define, so BEAM raises UndefinedFunctionError.
  def main do
    IO.inspect(put_in(%NativeAccessPlainStruct{a: 1}[:a], 2).a)
  end

  # The same bracket path on a plain map is native, and so is a dot path on
  # the struct, which updates the field without Access.
  def supported do
    map = put_in(%{a: 1}[:a], 2)
    struct = put_in(%NativeAccessPlainStruct{a: 1}.a, 2)
    updated = update_in(struct.a, fn value -> {value} end)
    IO.inspect({map[:a], update_in(map[:a], fn value -> {value} end)[:a], struct.a, updated.a})
  end
end
