Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.BinaryDevice do
  import Kernel, except: [or: 2]
  import ExNative.Frontend.KernelConditionals, only: [or: 2]
  alias ExNative.Native.IoRequest

  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :host_put_chars, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :io_input_device, 1}}
  @compile {:no_warn_undefined, {:exnative_bif, :raw_file_write, 2}}
  @compile {:no_warn_undefined, {:exnative_bif, :raw_file_check_owner, 1}}
  @compile {:no_warn_undefined, {IoRequest, :request, 2}}

  def write(data), do: write(:stdio, data)
  def write(device, data), do: :io.put_chars(standard_device(device), chardata(data))

  def puts(item), do: puts(:stdio, item)

  def puts(device, item) when is_atom(device) or is_pid(device) do
    :io.put_chars(standard_device(device), [chardata(item), 10])
  end

  def chardata(list) when is_list(list), do: list
  def chardata(other), do: String.Chars.to_string(other)

  def standard_device(:stdio), do: :standard_io
  def standard_device(:stderr), do: :standard_error
  def standard_device(device), do: device

  def write_file_device(device, data) when is_atom(device) or is_pid(device) do
    write_iodata(data, fn bytes ->
      write_latin1(:exnative_bif.io_input_device(device), bytes)
    end)
  end

  def write_file_device(_device, _data), do: {:error, :badarg}

  def write_raw_device(device, data) do
    :ok = :exnative_bif.raw_file_check_owner(device)
    write_iodata(data, fn bytes -> :exnative_bif.raw_file_write(device, bytes) end)
  end

  defp write_iodata(data, write) do
    bytes =
      try do
        :erlang.iolist_to_binary(data)
      rescue
        ArgumentError -> :badarg
      end

    case bytes do
      binary when is_binary(binary) ->
        write.(binary)

      :badarg ->
        {:error, :badarg}
    end
  end

  defp write_latin1(device, bytes) when device === :standard_io or device === :standard_error do
    write_utf8(device, :unicode.characters_to_binary(bytes, :latin1, :utf8))
  end

  defp write_latin1(pid, bytes) when is_pid(pid),
    do: IoRequest.request(pid, {:put_chars, :latin1, bytes})

  defp write_latin1(_device, _bytes), do: {:error, :arguments}

  defp write_utf8(:standard_io, output) when is_binary(output),
    do: :exnative_bif.host_put_chars(:standard_io, output)

  defp write_utf8(:standard_error, output) when is_binary(output),
    do: :exnative_bif.host_put_chars(:standard_error, output)

  defp write_utf8(_device, _output), do: {:error, :arguments}
end

defmodule ExNative.Std.IO do
  @compile {:no_warn_undefined, ExNative.Native.IOWarning}

  def warn(message, info), do: ExNative.Native.IOWarning.warn(message, info)

  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]
  import ExNative.Native.BinaryDevice, only: [chardata: 1, standard_device: 1]

  @moduledoc false

  def binwrite(data), do: binwrite(:standard_io, data)

  def binwrite(device, data) when is_binary(data) or is_list(data) do
    case :file.write(standard_device(device), data) do
      {:error, reason} -> :erlang.error(reason)
      result -> result
    end
  end

  def gets(prompt), do: gets(:stdio, prompt)
  def gets(device, prompt), do: :io.get_line(standard_device(device), chardata(prompt))

  def getn(prompt), do: getn(:stdio, prompt, 1)
  def getn(prompt, :eof), do: getn(:stdio, prompt, :eof)

  def getn(prompt, count) when is_integer(count) and count > 0 do
    getn(:stdio, prompt, count)
  end

  def getn(device, prompt) when not is_integer(prompt), do: getn(device, prompt, 1)

  def getn(device, prompt, :eof), do: read_to_end(standard_device(device), chardata(prompt), [])

  def getn(device, prompt, count) when is_integer(count) and count > 0 do
    :io.get_chars(standard_device(device), chardata(prompt), count)
  end

  def stream, do: stream(:stdio, :line)
  def stream(mode), do: stream(:stdio, mode)
  def stream(device, :line), do: stream_of(device, false, :line)

  def stream(device, width) when is_integer(width) and width > 0,
    do: stream_of(device, false, width)

  def binstream, do: binstream(:stdio, :line)
  def binstream(mode), do: binstream(:stdio, mode)
  def binstream(device, :line), do: stream_of(device, true, :line)

  def binstream(device, width) when is_integer(width) and width > 0,
    do: stream_of(device, true, width)

  defp stream_of(device, raw, width) do
    %IO.Stream{device: standard_device(device), raw: raw, line_or_bytes: width}
  end

  def binread(mode), do: binread(:stdio, mode)

  def binread(device, :line), do: file_data(:file.read_line(standard_device(device)))

  def binread(device, :eof), do: read_binary_to_end(standard_device(device), [])

  def binread(device, count) when is_integer(count) and count >= 0 do
    file_data(:file.read(standard_device(device), count))
  end

  def read(mode), do: read(:stdio, mode)

  def read(device, :line), do: :io.get_line(standard_device(device), [])

  def read(device, :eof), do: read_to_end(standard_device(device), [], [])

  def read(device, count) when is_integer(count) and count >= 0 do
    :io.get_chars(standard_device(device), [], count)
  end

  def iodata_empty?(<<>>), do: true
  def iodata_empty?([]), do: true
  def iodata_empty?([head | tail]), do: iodata_empty?(head) and iodata_empty?(tail)
  def iodata_empty?(_), do: false

  defp file_data({:ok, binary}), do: binary
  defp file_data(other), do: other

  defp read_binary_to_end(device, chunks) do
    case :file.read(device, 4096) do
      {:ok, data} -> read_binary_to_end(device, [data | chunks])
      :eof when chunks == [] -> :eof
      :eof -> :erlang.iolist_to_binary(:lists.reverse(chunks))
      other -> other
    end
  end

  defp read_to_end(device, prompt, lines) do
    case :io.get_line(device, prompt) do
      :eof when lines == [] -> :eof
      :eof -> finish_lines(:lists.reverse(lines))
      line when is_binary(line) -> read_to_end(device, [], [line | lines])
      line when is_list(line) -> read_to_end(device, [], [line | lines])
      error -> error
    end
  end

  defp finish_lines([first | _] = lines) when is_binary(first), do: :erlang.iolist_to_binary(lines)
  defp finish_lines([first | _] = lines) when is_list(first), do: List.flatten(lines)
end
