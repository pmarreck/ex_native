defmodule ExNative.Std.Erlang.LoggerStdH do
  @moduledoc false

  @compile {:no_warn_undefined, ExNative.Native.LoggerStandardDevice}
  alias ExNative.Native.LoggerStandardDevice, as: Device

  def adding_handler(%{id: id} = handler) do
    opts = Map.get(handler, :config, %{})
    limits = default_overload_options()
    device_options = Map.drop(opts, [:filesync_repeat_interval | Map.keys(limits)])

    case check_config(id, :set, :undefined, device_options) do
      {:ok, %{type: type} = device_config} ->
        case start_device(registered_name(id), type) do
          {:ok, owner} ->
            public = Map.merge(limits, device_config)
            internal = %{public: public, owner: owner}
            {:ok, Map.put(handler, :config, internal)}

          {:error, _} = error ->
            error
        end

      {:error, _} = error ->
        error
    end
  end

  defp start_device(name, :standard_io), do: Device.start(name, :standard_io)
  defp start_device(name, :standard_error), do: Device.start(name, :standard_error)
  defp start_device(name, {:device, device}), do: Device.start(name, device)
  defp start_device(_name, device), do: {:error, {:unsupported_logger_device, device}}

  def removing_handler(%{config: %{owner: owner}}), do: Device.stop(owner)

  def filter_config(%{config: %{public: public}} = handler), do: Map.put(handler, :config, public)

  def log(event, %{config: %{owner: owner}, formatter: {module, options}}) do
    text = :erlang.apply(module, :format, [event, options])
    result = ExNative.Native.ListUnicode.formatter_bytes(text)
    case result do
      bytes when is_binary(bytes) -> Device.write(owner, bytes)
      _ -> Device.write(owner, "FORMATTER ERROR: bad return value\n")
    end
  end

  def filesync(id) when is_atom(id) do
    name = registered_name(id)
    case Process.whereis(name) do
      nil -> :erlang.exit({:noproc, {:gen_server, :call, [name, :filesync]}})
      owner -> Device.sync(owner)
    end
  end

  def filesync(id), do: {:error, {:badarg, {:filesync, [id]}}}

  defp registered_name(id), do: :erlang.binary_to_atom(<<"logger_std_h_", Atom.to_string(id)::binary>>, :utf8)

  defp default_overload_options do
    %{
      sync_mode_qlen: 10, drop_mode_qlen: 200, flush_qlen: 1000,
      burst_limit_enable: true, burst_limit_max_count: 500, burst_limit_window_time: 1000,
      overload_kill_enable: false, overload_kill_qlen: 20_000,
      overload_kill_mem_size: 3_000_000, overload_kill_restart_after: 5000
    }
  end

  def check_config(name, :set, :undefined, options),
    do: validate(default_config(name, normalize_path(options)))

  def check_config(name, operation, previous, options) when is_map(previous) do
    fixed = fixed_options(previous)
    base =
      case operation do
        :set -> default_config(name, fixed)
        :update -> previous
      end

    merged = Map.merge(base, normalize_path(options))
    proposed = fixed_options(merged)
    case proposed === fixed do
      true -> validate(merged)
      false -> {:error, {:illegal_config_change, :logger_std_h, fixed, proposed}}
    end
  end

  defp fixed_options(config), do: Map.take(config, [:type, :file, :modes])

  defp normalize_path(%{type: {:file, path, modes}} = options),
    do: put_path_options(options, path, modes)

  defp normalize_path(%{type: {:file, path}} = options),
    do: Map.merge(options, %{type: :file, file: :filename.absname(path)})

  defp normalize_path(%{file: path} = options), do: Map.put(options, :file, :filename.absname(path))
  defp normalize_path(%{} = options), do: options

  defp put_path_options(options, path, modes),
    do: Map.merge(options, %{type: :file, file: :filename.absname(path), modes: modes})

  defp default_config(name, %{type: :file} = options), do: Map.merge(file_defaults(name), options)
  defp default_config(_name, %{type: _} = options), do: options
  defp default_config(name, %{file: _} = options), do: Map.merge(file_defaults(name), options)
  defp default_config(_name, %{} = options), do: Map.put(options, :type, :standard_io)

  defp file_defaults(name) do
    %{
      type: :file,
      file: :filename.absname(:erlang.atom_to_list(name)),
      modes: [:raw, :append],
      file_check: 0,
      max_no_bytes: :infinity,
      max_no_files: 0,
      compress_on_rotate: false
    }
  end

  defp validate(%{type: type} = options) do
    case invalid_option(type, Map.to_list(options)) do
      :none -> {:ok, complete_options(options)}
      {key, _value} ->
        # Select the rejected entry from the input so its key and value
        # retain the same constraints as the original options.
        rejected = :maps.intersect(%{key => true}, options)
        {:error, {:invalid_config, :logger_std_h, rejected}}
    end
  end

  defp invalid_option(_type, []), do: :none

  defp invalid_option(type, [{key, value} | rest]) do
    case accepts_option(type, key, value) do
      true -> invalid_option(type, rest)
      false -> {key, value}
    end
  end

  defp accepts_option(_type, :type, :standard_io), do: true
  defp accepts_option(_type, :type, :standard_error), do: true
  defp accepts_option(_type, :type, :file), do: true
  defp accepts_option(_type, :type, {:device, _}), do: true
  defp accepts_option(:file, :file, name), do: is_list(name)
  defp accepts_option(:file, :modes, modes), do: is_list(modes)
  defp accepts_option(:file, :max_no_bytes, :infinity), do: true
  defp accepts_option(:file, :max_no_bytes, size), do: :erlang.andalso(is_integer(size), size > 0)
  defp accepts_option(:file, :max_no_files, count), do: :erlang.andalso(is_integer(count), count >= 0)
  defp accepts_option(:file, :compress_on_rotate, enabled), do: is_boolean(enabled)
  defp accepts_option(:file, :file_check, interval), do: :erlang.andalso(is_integer(interval), interval >= 0)
  defp accepts_option(_, _, _), do: false

  defp complete_options(%{modes: modes} = options), do: Map.put(options, :modes, complete_modes(modes))
  defp complete_options(options), do: Map.put(options, :filesync_repeat_interval, :no_repeat)

  defp complete_modes(modes) do
    {writing?, raw?, delayed?} = mode_flags(modes, false, false, false)
    modes = ensure_mode(modes, :append, writing?)
    modes = ensure_mode(modes, :raw, raw?)
    ensure_mode(modes, :delayed_write, delayed?)
  end

  defp ensure_mode(modes, _mode, true), do: modes
  defp ensure_mode(modes, mode, false), do: [mode | modes]

  defp mode_flags([], writing?, raw?, delayed?), do: {writing?, raw?, delayed?}

  defp mode_flags([:write | rest], _writing?, raw?, delayed?),
    do: mode_flags(rest, true, raw?, delayed?)

  defp mode_flags([:append | rest], _writing?, raw?, delayed?),
    do: mode_flags(rest, true, raw?, delayed?)

  defp mode_flags([:exclusive | rest], _writing?, raw?, delayed?),
    do: mode_flags(rest, true, raw?, delayed?)

  defp mode_flags([:raw | rest], writing?, _raw?, delayed?),
    do: mode_flags(rest, writing?, true, delayed?)

  defp mode_flags([:delayed_write | rest], writing?, raw?, _delayed?),
    do: mode_flags(rest, writing?, raw?, true)

  defp mode_flags([{:delayed_write, _, _} | rest], writing?, raw?, _delayed?),
    do: mode_flags(rest, writing?, raw?, true)

  defp mode_flags([_ | rest], writing?, raw?, delayed?),
    do: mode_flags(rest, writing?, raw?, delayed?)
end
