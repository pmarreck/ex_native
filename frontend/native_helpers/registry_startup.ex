Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.RegistryStartup do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false

  def start_link(options) do
    mode = key_mode(Keyword.get(options, :keys, nil))
    name = startup_name(:lists.keyfind(:name, 1, options))
    metadata = metadata_entries(Keyword.get(options, :meta, []))
    partitions = partition_count(Keyword.get(options, :partitions, 1))
    listeners = Keyword.get(options, :listeners, [])
    listeners = named_processes(listeners, listeners)
    validate_compressed(Keyword.get(options, :compressed, false))
    GenServer.start_link(ExNative.Native.RegistryOwner, {name, partitions, metadata, mode, listeners}, name: name)
  end

  defp key_mode(:unique), do: :unique
  defp key_mode(:duplicate), do: :duplicate_pid
  defp key_mode({:duplicate, :pid}), do: :duplicate_pid
  defp key_mode({:duplicate, :key}), do: :duplicate_key

  defp key_mode(other) do
    invalid_option("expected :keys to be given and be one of :unique, :duplicate, {:duplicate, :key}, or {:duplicate, :pid}, got: ", other)
  end

  defp startup_name({:name, name}) when is_atom(name), do: name
  defp startup_name({:name, other}), do: invalid_option("expected :name to be an atom, got: ", other)
  defp startup_name(false), do: :erlang.error(ArgumentError.exception("expected :name option to be present"))

  defp metadata_entries(entries) when is_list(entries) do
    case keyword_list?(entries) do
      true -> entries
      false -> invalid_option("expected :meta to be a keyword list, got: ", entries)
    end
  end

  defp metadata_entries(other), do: invalid_option("expected :meta to be a keyword list, got: ", other)

  defp keyword_list?([]), do: true
  defp keyword_list?([{key, _value} | rest]) when is_atom(key), do: keyword_list?(rest)
  defp keyword_list?(_), do: false

  defp partition_count(count) when is_integer(count) and count > 0, do: count
  defp partition_count(other), do: invalid_option("expected :partitions to be a positive integer, got: ", other)

  defp named_processes([], _), do: []
  defp named_processes([name | rest], original) when is_atom(name) do
    [name | named_processes(rest, original)]
  end

  defp named_processes(_, original) do
    invalid_option("expected :listeners to be a list of named processes, got: ", original)
  end

  defp validate_compressed(value) when is_boolean(value), do: :ok
  defp validate_compressed(other), do: invalid_option("expected :compressed to be a boolean, got: ", other)

  defp invalid_option(prefix, value) do
    :erlang.error(ArgumentError.exception(:erlang.iolist_to_binary([prefix, inspect(value)])))
  end
end

defmodule ExNative.Std.Registry do
  @moduledoc false

  def child_spec(options) do
    %{
      id: Keyword.get(options, :name, Registry),
      start: {Registry, :start_link, [options]},
      type: :supervisor
    }
  end
end
