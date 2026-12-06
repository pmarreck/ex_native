Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.CookedFile do
  @moduledoc false

  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  alias ExNative.Native.IoRequest

  @compile {:no_warn_undefined, {:exnative_bif, :cooked_file_descriptor, 3}}
  @compile {:no_warn_undefined, {:exnative_bif, :raw_binary_file_descriptor, 3}}
  @compile {:no_warn_undefined, {:exnative_bif, :raw_list_file_descriptor, 3}}
  @compile {:no_warn_undefined, {:exnative_bif, :cooked_file_read_utf8, 2}}

  def open(path, options) do
    case open_options(options, :list, :latin1, default_flags()) do
      {:ok, mode, encoding, flags} ->
        start(IO.chardata_to_string(path), flags, mode, encoding)

      {:error, reason} ->
        {:error, reason}
    end
  end

  def open_dynamic(path, options) when is_list(options) do
    case includes_mode?(options, :raw) do
      true -> open_raw(path, options)
      false -> open(path, options)
    end
  end

  def open_dynamic(_path, _options), do: {:error, :badarg}

  def open_raw(path, options) do
    case {includes_mode?(options, :binary), includes_mode?(options, :list)} do
      {true, false} -> open_raw_binary(path, options)
      _ -> open_raw_list(path, options)
    end
  end

  def open_raw_binary(path, options) do
    open_raw_with(path, options, &:exnative_bif.raw_binary_file_descriptor/3)
  end

  def open_raw_list(path, options) do
    open_raw_with(path, options, &:exnative_bif.raw_list_file_descriptor/3)
  end

  defp open_raw_with(path, options, backend) do
    case open_options(without_raw(options), :list, :latin1, default_flags()) do
      {:ok, _mode, _encoding, flags} ->
        backend.(IO.chardata_to_string(path), descriptor_modes(flags), raw_read_ahead(flags))

      {:error, reason} ->
        {:error, reason}
    end
  end

  defp includes_mode?([], _), do: false
  defp includes_mode?([mode | _], mode), do: true
  defp includes_mode?([_ | rest], mode), do: includes_mode?(rest, mode)

  defp without_raw([]), do: []
  defp without_raw([:raw | rest]), do: without_raw(rest)
  defp without_raw([mode | rest]), do: [mode | without_raw(rest)]

  def close(device) when is_pid(device) do
    case IoRequest.file(device, :close) do
      {:error, :terminated} -> :ok
      reply -> reply
    end
  end

  def close(_), do: {:error, :badarg}

  def sync(device) when is_pid(device), do: IoRequest.file(device, :sync)
  def sync(_), do: {:error, :badarg}

  def datasync(device) when is_pid(device), do: IoRequest.file(device, :datasync)
  def datasync(_), do: {:error, :badarg}

  def position(device, at) when is_pid(device), do: IoRequest.file(device, {:position, at})
  def position(_, _), do: {:error, :badarg}

  def pread(device, at, count) when is_pid(device), do: IoRequest.file(device, {:pread, at, count})
  def pread(_, _, _), do: {:error, :badarg}

  defp start(path, flags, mode, encoding) do
    opener = self()
    token = make_ref()
    {device, readiness} = spawn_monitor(fn -> launch(path, flags, opener, token, mode, encoding) end)

    receive do
      {:file_open_reply, ^token, :ok} ->
        Process.demonitor(readiness, [:flush])
        {:ok, device}

      {:file_open_reply, ^token, {:error, reason}} ->
        Process.demonitor(readiness, [:flush])
        {:error, reason}

      {:DOWN, ^readiness, :process, ^device, reason} ->
        {:error, reason}
    end
  end

  defp launch(path, flags, opener, token, mode, encoding) do
    case :exnative_bif.cooked_file_descriptor(path, descriptor_modes(flags), cooked_read_ahead(flags, mode)) do
      {:ok, handle} ->
        owner_monitor = Process.monitor(opener)
        send(opener, {:file_open_reply, token, :ok})
        serve(handle, owner_monitor, mode, encoding)

      {:error, _} = error ->
        send(opener, {:file_open_reply, token, error})
        :ok
    end
  end

  defp descriptor_modes({read, write, append, exclusive, _read_ahead}) do
    [
      include_flag(read, :read),
      include_flag(write, :write),
      include_flag(append, :append),
      include_flag(exclusive, :exclusive)
    ]
  end

  defp include_flag(true, flag), do: flag
  defp include_flag(false, _flag), do: nil

  defp cooked_read_ahead({_, false, false, false, :default}, :list), do: 4096
  defp cooked_read_ahead(flags, _mode), do: raw_read_ahead(flags)

  defp raw_read_ahead({_, _, _, _, :default}), do: 0
  defp raw_read_ahead({_, _, _, _, size}) when is_integer(size), do: size

  defp serve(handle, owner_monitor, mode, encoding) do
    next =
      receive do
        {:io_request, from, reference, request} when is_pid(from) ->
          reply(from, :io_reply, reference, io(request, handle, mode, encoding))

        {:file_request, from, reference, request} when is_pid(from) ->
          reply(from, :file_reply, reference, file(request, handle, mode, encoding))

        {:DOWN, ^owner_monitor, :process, _opener, reason} ->
          {:stop, reason}

        _other ->
          {:continue, mode, encoding}
      end

    case next do
      {:continue, mode, encoding} -> serve(handle, owner_monitor, mode, encoding)
      {:stop, :normal} -> :ok
      {:stop, reason} -> exit(reason)
    end
  end

  defp reply(from, tag, reference, {:reply, message, mode, encoding}) do
    send_reply(from, tag, reference, message)
    {:continue, mode, encoding}
  end

  defp reply(from, tag, reference, {:stop, message, reason}) do
    send_reply(from, tag, reference, message)
    {:stop, reason}
  end

  defp send_reply(from, :io_reply, reference, message), do: send(from, {:io_reply, reference, message})
  defp send_reply(from, :file_reply, reference, message), do: send(from, {:file_reply, reference, message})

  defp file(:close, handle, _mode, _encoding) do
    case :file.close(handle) do
      :ok -> {:stop, :ok, :normal}
      {:error, reason} = error -> {:stop, error, reason}
    end
  end

  defp file({:position, position}, handle, mode, encoding) do
    {:reply, seek(handle, position), mode, encoding}
  end

  defp file({:pread, position, count}, handle, mode, encoding) do
    case seek(handle, position) do
      {:ok, _} ->
        case cast(read_chars(handle, count, encoding), mode, encoding, :latin1) do
          {:ok, bytes} -> {:reply, {:ok, bytes}, mode, encoding}
          other -> io_result(other, mode, encoding)
        end

      {:error, _} = error ->
        {:reply, error, mode, encoding}
    end
  end

  defp file(:sync, handle, mode, encoding),
    do: {:reply, :file.sync(handle), mode, encoding}

  defp file(:datasync, handle, mode, encoding),
    do: {:reply, :file.datasync(handle), mode, encoding}

  defp file(_request, _handle, mode, encoding), do: {:reply, {:error, :badarg}, mode, encoding}

  defp seek(handle, position) when is_integer(position), do: :file.position(handle, position)
  defp seek(handle, :bof), do: :file.position(handle, :bof)
  defp seek(handle, :cur), do: :file.position(handle, :cur)
  defp seek(handle, :eof), do: :file.position(handle, :eof)
  defp seek(handle, {:bof, offset}) when is_integer(offset), do: :file.position(handle, {:bof, offset})
  defp seek(handle, {:cur, offset}) when is_integer(offset), do: :file.position(handle, {:cur, offset})
  defp seek(handle, {:eof, offset}) when is_integer(offset), do: :file.position(handle, {:eof, offset})
  defp seek(_handle, _position), do: {:error, :badarg}

  defp io({:get_chars, output, _prompt, count}, handle, mode, encoding) do
    case cast(read_chars(handle, count, encoding), mode, encoding, output) do
      {:ok, bytes} -> {:reply, bytes, mode, encoding}
      other -> io_result(other, mode, encoding)
    end
  end

  defp io({:get_line, output, _prompt}, handle, mode, encoding) do
    case cast(:file.read_line(handle), mode, encoding, output) do
      {:ok, bytes} -> {:reply, bytes, mode, encoding}
      other -> io_result(other, mode, encoding)
    end
  end

  defp io({:put_chars, input, data}, handle, mode, encoding) do
    result =
      case transcode(data, input, encoding) do
        bytes when is_binary(bytes) -> :file.write(handle, bytes)
        _ -> {:error, {:no_translation, input, encoding}}
      end

    io_result(result, mode, encoding)
  end

  defp io(:getopts, _handle, mode, encoding) do
    {:reply, [binary: mode === :binary, encoding: encoding], mode, encoding}
  end

  defp io({:setopts, options}, _handle, mode, encoding) do
    case set_options(options, :unchanged, :unchanged) do
      {:ok, read_mode, input} ->
        {:reply, :ok, keep_or_replace(read_mode, mode), keep_or_replace(input, encoding)}

      {:error, _} = error ->
        {:reply, error, mode, encoding}
    end
  end

  defp io(request, _handle, mode, encoding) do
    {:reply, {:error, {:request, request}}, mode, encoding}
  end

  defp io_result({:error, :badarg} = error, mode, encoding), do: {:reply, error, mode, encoding}
  defp io_result({:error, reason} = error, _mode, _encoding), do: {:stop, error, reason}
  defp io_result(result, mode, encoding), do: {:reply, result, mode, encoding}

  defp read_chars(handle, count, :latin1), do: :file.read(handle, count)
  defp read_chars(handle, count, :unicode), do: :exnative_bif.cooked_file_read_utf8(handle, count)

  defp cast({:ok, bytes}, :binary, input, output) do
    case transcode(bytes, input, output) do
      data when is_binary(data) -> {:ok, data}
      _ -> {:error, {:no_translation, input, output}}
    end
  end

  defp cast({:ok, bytes}, :list, :latin1, _output) do
    {:ok, :erlang.binary_to_list(bytes)}
  end

  defp cast({:ok, bytes}, :list, :unicode, _output) do
    case :unicode.characters_to_list(bytes) do
      data when is_list(data) -> {:ok, data}
      _ -> {:error, :invalid_unicode}
    end
  end

  defp cast(result, _mode, _input, _output), do: result

  defp transcode(data, :latin1, :latin1), do: :erlang.iolist_to_binary(data)
  defp transcode(data, :latin1, :unicode), do: :unicode.characters_to_binary(data, :latin1, :unicode)
  defp transcode(data, :unicode, :unicode), do: :unicode.characters_to_binary(data, :unicode, :unicode)

  defp transcode(data, :unicode, :latin1) do
    case :unicode.characters_to_binary(data) do
      bytes when is_binary(bytes) -> :unicode.characters_to_binary(bytes, :unicode, :latin1)
      error -> error
    end
  end

  defp default_flags, do: {false, false, false, false, :default}

  defp open_options([], _mode, _encoding, {_, _, _, _, :invalid_size}), do: {:error, :badarg}
  defp open_options([], mode, encoding, flags), do: {:ok, mode, encoding, flags}
  defp open_options([:binary | rest], _mode, encoding, flags), do: open_options(rest, :binary, encoding, flags)
  defp open_options([:latin1 | rest], mode, _encoding, flags), do: open_options(rest, mode, :latin1, flags)
  defp open_options([:unicode | rest], mode, _encoding, flags), do: open_options(rest, mode, :unicode, flags)

  defp open_options([{:encoding, value} | rest], mode, _encoding, flags) do
    case encoding(value) do
      {:ok, normalized} -> open_options(rest, mode, normalized, flags)
      {:error, _} = error -> error
    end
  end

  defp open_options([:read_ahead | rest], mode, encoding, flags) do
    open_options(rest, mode, encoding, set_read_ahead(flags, 65536))
  end

  defp open_options([{:read_ahead, size} | rest], mode, encoding, flags)
       when is_integer(size) and size >= 0 do
    open_options(rest, mode, encoding, set_read_ahead(flags, size))
  end

  defp open_options([{:read_ahead, _} | rest], mode, encoding, flags) do
    open_options(rest, mode, encoding, set_read_ahead(flags, :invalid_size))
  end

  defp open_options([flag | rest], mode, encoding, flags)
       when flag === :read or flag === :write or flag === :append or flag === :exclusive do
    open_options(rest, mode, encoding, access_flag(flag, flags))
  end

  defp open_options([flag | _rest], _mode, _encoding, _flags)
       when flag === :raw or flag === :ram or flag === :compressed or flag === :compressed_one or
              flag === :delayed_write or flag === :sync or flag === :directory,
       do: {:error, :enotsup}

  defp open_options([_ignored | rest], mode, encoding, flags), do: open_options(rest, mode, encoding, flags)
  defp open_options(_other, _mode, _encoding, _flags), do: {:error, :badarg}

  defp access_flag(:read, {_, write, append, exclusive, size}), do: {true, write, append, exclusive, size}
  defp access_flag(:write, {read, _, append, exclusive, size}), do: {read, true, append, exclusive, size}
  defp access_flag(:append, {read, write, _, exclusive, size}), do: {read, write, true, exclusive, size}
  defp access_flag(:exclusive, {read, write, append, _, size}), do: {read, write, append, true, size}

  defp set_read_ahead({read, write, append, exclusive, _}, size), do: {read, write, append, exclusive, size}

  defp set_options([], mode, input), do: {:ok, mode, input}
  defp set_options([:binary | rest], mode, input), do: set_options(rest, keep_or_replace(mode, :binary), input)
  defp set_options([:list | rest], mode, input), do: set_options(rest, keep_or_replace(mode, :list), input)
  defp set_options([{:binary, true} | rest], mode, input), do: set_options(rest, keep_or_replace(mode, :binary), input)
  defp set_options([{:binary, false} | rest], mode, input), do: set_options(rest, keep_or_replace(mode, :list), input)
  defp set_options([:latin1 | rest], mode, input), do: set_options(rest, mode, keep_or_replace(input, :latin1))
  defp set_options([:unicode | rest], mode, input), do: set_options(rest, mode, keep_or_replace(input, :unicode))

  defp set_options([{:encoding, value} | rest], mode, :unchanged) do
    case encoding(value) do
      {:ok, input} -> set_options(rest, mode, input)
      {:error, _} = error -> error
    end
  end

  defp set_options([{:encoding, _} | rest], mode, input), do: set_options(rest, mode, input)
  defp set_options(_other, _mode, _input), do: {:error, :enotsup}

  defp encoding(:unicode), do: {:ok, :unicode}
  defp encoding(:utf8), do: {:ok, :unicode}
  defp encoding(:latin1), do: {:ok, :latin1}
  defp encoding(_), do: {:error, :badarg}

  defp keep_or_replace(:unchanged, current), do: current
  defp keep_or_replace(value, _current), do: value
end
