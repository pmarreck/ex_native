Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Native.FileStream do
  @moduledoc false

  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]
  alias ExNative.Native.{BinaryDevice, CookedFile}

  @compile {:no_warn_undefined, {CookedFile, :open_raw, 2}}

  def build(path, width, modes) do
    validate_offset(:lists.keyfind(:read_offset, 1, modes))
    raw = :lists.keyfind(:encoding, 1, modes) === false

    %File.Stream{
      path: path,
      line_or_bytes: width,
      modes: stream_modes(raw, modes),
      raw: raw,
      node: node()
    }
  end

  defp validate_offset(false), do: :ok
  defp validate_offset({:read_offset, offset}) when is_integer(offset) and offset >= 0, do: :ok

  defp validate_offset({:read_offset, offset}) do
    shown = inspect(offset)

    :erlang.error(%ArgumentError{
      message: <<"expected :read_offset to be a non-negative integer, got: ", shown::binary>>
    })
  end

  defp stream_modes(false, modes), do: modes

  defp stream_modes(true, modes) do
    case :lists.keyfind(:read_ahead, 1, modes) do
      {:read_ahead, false} -> [:raw | :lists.keydelete(:read_ahead, 1, modes)]
      false -> [:raw, :read_ahead | modes]
      _option -> [:raw | modes]
    end
  end

  def open_reader(stream) do
    device = reader_device(stream)
    prepare_reader(device, stream)
    device
  end

  defp reader_device(stream), do: open(stream.path, read_modes(stream.modes))

  def open_raw_writer(%File.Stream{path: path, modes: modes}) do
    opened(CookedFile.open_raw(path, [:write | write_modes(modes)]), path)
  end

  def open_text_writer(%File.Stream{path: path, modes: modes}) do
    open(path, [:write | write_modes(modes)])
  end

  defp open(path, modes), do: opened(:file.open(path, modes), path)

  defp opened({:ok, device}, _path), do: device

  defp opened({:error, reason}, path) do
    :erlang.error(%File.Error{action: "stream", path: path, reason: reason})
  end

  defp stream_error(path, reason) do
    :erlang.error(%File.Error{action: "stream", path: path, reason: reason})
  end

  defp read_modes([]), do: []
  defp read_modes([:write | rest]), do: read_modes(rest)
  defp read_modes([:append | rest]), do: read_modes(rest)
  defp read_modes([:trim_bom | rest]), do: read_modes(rest)
  defp read_modes([mode | rest]), do: [mode | read_modes(rest)]

  defp write_modes([]), do: []
  defp write_modes([:read | rest]), do: write_modes(rest)
  defp write_modes([mode | rest]), do: [mode | write_modes(rest)]

  defp read_offset(modes) do
    case :lists.keyfind(:read_offset, 1, modes) do
      {:read_offset, offset} when is_integer(offset) -> offset
      _ -> 0
    end
  end

  defp prepare_reader(device, stream) do
    trim_bom(device, stream.raw, trim_bom?(stream))

    case read_offset(stream.modes) do
      0 -> :ok
      bytes ->
        {:ok, _} = :file.position(device, {:cur, bytes})
        :ok
    end
  end

  defp trim_bom?(stream), do: :lists.member(:trim_bom, stream.modes)

  defp trim_bom(_device, _raw, false), do: 0

  defp trim_bom(device, true, true) do
    offset = bom_size(IO.binread(device, 4))
    {:ok, _} = :file.position(device, offset)
    offset
  end

  defp trim_bom(device, false, true) do
    case bom_size(IO.read(device, 1)) do
      0 ->
        {:ok, _} = :file.position(device, 0)
        0

      _ -> 1
    end
  end

  defp bom_size(<<239, 187, 191, _::binary>>), do: 3
  defp bom_size(<<254, 255, _::binary>>), do: 2
  defp bom_size(<<255, 254, _::binary>>), do: 2
  defp bom_size(<<0, 0, 254, 255, _::binary>>), do: 4
  defp bom_size(_), do: 0

  def next(device, raw, width) do
    case read(device, raw, width) do
      :eof -> {:halt, device}
      {:error, reason} -> :erlang.error(%IO.StreamError{reason: reason})
      item -> {[item], device}
    end
  end

  defp read(device, true, width), do: IO.binread(device, width)
  defp read(device, false, width), do: IO.read(device, width)

  def count_lines(stream) do
    device = reader_device(stream)

    try do
      prepare_reader(device, stream)
      {:ok, count_line_blocks(device, stream.raw, stream.path, 0, ?\n)}
    after
      :file.close(device)
    end
  end

  defp count_line_blocks(device, raw, path, count, last_byte) do
    case read(device, raw, 65_536) do
      <<>> ->
        count_line_blocks(device, raw, path, count, last_byte)

      data when is_binary(data) ->
        lines = length(:binary.matches(data, "\n"))
        count_line_blocks(device, raw, path, count + lines, :binary.last(data))

      :eof ->
        case last_byte do
          ?\n -> count
          _ -> count + 1
        end

      {:error, reason} ->
        stream_error(path, reason)
    end
  end

  def count_raw_chunks(stream, width) do
    case File.stat(stream.path) do
      {:ok, %File.Stat{size: 0}} ->
        {:error, Enumerable.File.Stream}

      {:ok, %File.Stat{size: size}} ->
        unread = max(size - raw_bom_bytes(stream, trim_bom?(stream)) - read_offset(stream.modes), 0)
        {:ok, chunks_for(unread, width)}

      {:error, reason} ->
        stream_error(stream.path, reason)
    end
  end

  defp chunks_for(bytes, width) when is_integer(width) do
    quotient = div(bytes, width)

    case rem(bytes, width) do
      0 -> quotient
      _ -> quotient + 1
    end
  end

  defp chunks_for(_bytes, _width), do: :erlang.error(:badarith)

  defp raw_bom_bytes(_stream, false), do: 0

  defp raw_bom_bytes(stream, true) do
    device = reader_device(stream)

    try do
      trim_bom(device, true, true)
    after
      :file.close(device)
    end
  end

  def write_raw(device, item) when is_binary(item) or is_list(item) do
    case BinaryDevice.write_raw_device(device, item) do
      {:error, reason} -> :erlang.error(reason)
      :ok -> :ok
    end
  end
end

defmodule ExNative.Std.Enumerable.File.Stream do
  @moduledoc false
  alias ExNative.Native.FileStream

  def reduce(stream, {:halt, accumulator}, _reducer) do
    device = FileStream.open_reader(stream)
    :file.close(device)
    {:halted, accumulator}
  end

  def reduce(stream, command, reducer) do
    raw = stream.raw
    width = stream.line_or_bytes

    resource =
      Stream.resource(
        fn -> FileStream.open_reader(stream) end,
        fn device -> FileStream.next(device, raw, width) end,
        &:file.close/1
      )

    Enumerable.reduce(resource, command, reducer)
  end

  def count(%File.Stream{line_or_bytes: :line} = stream), do: FileStream.count_lines(stream)

  def count(%File.Stream{raw: true, line_or_bytes: width} = stream),
    do: FileStream.count_raw_chunks(stream, width)

  def count(_stream), do: {:error, Enumerable.File.Stream}
  def member?(_stream, _member), do: {:error, Enumerable.File.Stream}
  def slice(_stream), do: {:error, Enumerable.File.Stream}
end

defmodule ExNative.Std.Collectable.File.Stream do
  @moduledoc false
  alias ExNative.Native.FileStream

  def into(%File.Stream{raw: true} = stream) do
    collector(FileStream.open_raw_writer(stream), stream, &FileStream.write_raw/2)
  end

  def into(%File.Stream{raw: false} = stream) do
    collector(FileStream.open_text_writer(stream), stream, &IO.write/2)
  end

  defp collector(device, stream, write) do
    {:ok,
     fn
       :ok, {:cont, item} ->
         write.(device, item)

       :ok, :done ->
         :ok = :file.close(device)
         stream

       :ok, :halt ->
         :ok = :file.close(device)
     end}
  end
end
