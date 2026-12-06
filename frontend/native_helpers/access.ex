Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.Access do
  @moduledoc false
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]
  # Access.get/3 and Access.get_and_update/3, written from Elixir's
  # documented behavior and observed results, and compared with Elixir's
  # Access on BEAM. put_in/2, update_in/2, and get_and_update_in/2 call
  # get_and_update/3 for each bracket in a path such as
  # data.user["profile"].name. The compiler reads a bracket on a map or a
  # keyword list directly, and calls get/3 when the container may be either.
  # It rejects a struct container, which Access serves through the struct
  # module's own fetch/2 and get_and_update/3.

  def get(map, key, default) when is_map(map) do
    case map do
      %{^key => value} -> value
      _ -> default
    end
  end

  def get(list, key, default) when is_list(list) and is_atom(key) do
    case :lists.keyfind(key, 1, list) do
      {_, value} -> value
      false -> default
    end
  end

  def get(list, key, _default) when is_list(list) and is_integer(key) do
    :erlang.error(ArgumentError.exception(IO.iodata_to_binary([
      "the Access module does not support accessing lists by index, got: ", inspect(key),
      "\n\nAccessing a list by index is typically discouraged in Elixir, ",
      "instead we prefer to use the Enum module to manipulate lists ",
      "as a whole. If you really must access a list element by index, ",
      "you can use Enum.at/2 or the functions in the List module"
    ])))
  end

  def get(list, key, _default) when is_list(list) do
    :erlang.error(ArgumentError.exception(IO.iodata_to_binary([
      "the Access module supports only keyword lists (with atom keys), got: ", inspect(key),
      "\n\nIf you want to search lists of tuples, use List.keyfind/3"
    ])))
  end

  def get(nil, _key, default), do: default

  def get_and_update(map, key, fun) when is_map(map), do: Map.get_and_update(map, key, fun)

  def get_and_update(list, key, fun) when is_list(list) and is_atom(key),
    do: Keyword.get_and_update(list, key, fun)

  def get_and_update(list, key, _fun) when is_list(list) and is_integer(key) do
    :erlang.error(ArgumentError.exception(IO.iodata_to_binary([
      "the Access module does not support accessing lists by index, got: ", inspect(key),
      "\n\nAccessing a list by index is typically discouraged in Elixir, ",
      "instead we prefer to use the Enum module to manipulate lists ",
      "as a whole. If you really must modify a list element by index, ",
      "you can use Access.at/1 or the functions in the List module"
    ])))
  end

  def get_and_update(list, key, _fun) when is_list(list) do
    :erlang.error(ArgumentError.exception(IO.iodata_to_binary([
      "the Access module supports only keyword lists (with atom keys), got: ", inspect(key)
    ])))
  end

  def get_and_update(nil, key, _fun) do
    :erlang.error(ArgumentError.exception(IO.iodata_to_binary([
      "could not put/update key ", inspect(key), " on a nil value"
    ])))
  end
end
