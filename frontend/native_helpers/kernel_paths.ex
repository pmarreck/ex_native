defmodule ExNative.Native.KernelPaths do
  @moduledoc false
  import Kernel, except: [get_in: 2, put_in: 3, update_in: 3, get_and_update_in: 3]
  # Kernel.get_in/2, put_in/3, update_in/3, and get_and_update_in/3 with a key
  # list known only at run time, written from Elixir's documented behavior
  # and observed results, and compared with Elixir's Kernel on BEAM. Each key
  # is read or updated through Access (native_helpers/access.ex), and a
  # function key is called as an accessor, as Access.key/1 returns.

  def get_in(nil, [_ | _]), do: nil
  def get_in(data, [head]) when is_function(head), do: head.(:get, data, fn value -> value end)
  def get_in(data, [head | tail]) when is_function(head), do: head.(:get, data, fn value -> get_in(value, tail) end)
  def get_in(data, [head]), do: Access.get(data, head)
  def get_in(data, [head | tail]), do: get_in(Access.get(data, head), tail)

  def put_in(data, [_ | _] = keys, value),
    do: :erlang.element(2, get_and_update_in(data, keys, fn _ -> {nil, value} end))

  def update_in(data, [_ | _] = keys, fun) when is_function(fun),
    do: :erlang.element(2, get_and_update_in(data, keys, fn value -> {nil, fun.(value)} end))

  def get_and_update_in(data, [head], fun) when is_function(head, 3),
    do: head.(:get_and_update, data, fun)

  def get_and_update_in(data, [head | tail], fun) when is_function(head, 3),
    do: head.(:get_and_update, data, fn value -> get_and_update_in(value, tail, fun) end)

  def get_and_update_in(data, [head], fun) when is_function(fun, 1),
    do: Access.get_and_update(data, head, fun)

  def get_and_update_in(data, [head | tail], fun) when is_function(fun, 1),
    do: Access.get_and_update(data, head, fn value -> get_and_update_in(value, tail, fun) end)
end
