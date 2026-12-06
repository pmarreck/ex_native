Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.File do
  @moduledoc false

  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  alias ExNative.Native.FileOpen

  @compile {:no_warn_undefined, {ExNative.Native.FileStream, :build, 3}}

  def open(path), do: open(path, [])

  def open(path, callback) when is_function(callback, 1), do: open(path, [], callback)

  def open(path, modes) when is_list(modes) do
    FileOpen.open(path, modes, nil, &:file.open/2)
  end

  def open(path, modes, callback) when is_list(modes) and is_function(callback, 1) do
    FileOpen.open(path, modes, callback, &:file.open/2)
  end

  def open!(path), do: open!(path, [])
  def open!(path, modes_or_callback), do: FileOpen.require_open(open(path, modes_or_callback), path)
  def open!(path, modes, callback), do: FileOpen.require_open(open(path, modes, callback), path)

  def close(device), do: :file.close(device)

  def stream!(path), do: stream!(path, :line, [])
  def stream!(path, modes) when is_list(modes), do: stream!(path, :line, modes)
  def stream!(path, :line), do: stream!(path, :line, [])
  def stream!(path, width) when is_integer(width), do: stream!(path, width, [])

  def stream!(path, modes, width) when is_list(modes) do
    :io.put_chars(
      :standard_error,
      "warning: File.stream!(path, modes, line_or_byte) is deprecated, invoke File.stream!(path, line_or_bytes, modes) instead\n"
    )

    stream!(path, width, modes)
  end

  def stream!(path, width, modes) do
    ExNative.Native.FileStream.build(IO.chardata_to_string(path), width, FileOpen.file_modes(modes))
  end
end

defmodule ExNative.Native.FileOpen do
  @moduledoc false

  def open(path, modes, nil, backend) do
    backend.(IO.chardata_to_string(path), file_modes(modes))
  end

  def open(path, modes, callback, backend) when is_function(callback, 1) do
    case open(path, modes, nil, backend) do
      {:error, _} = error ->
        error

      {:ok, device} ->
        try do
          {:ok, callback.(device)}
        after
          :ok = :file.close(device)
        end
    end
  end

  def open!(path, modes, callback, backend), do: require_open(open(path, modes, callback, backend), path)

  def require_open({:ok, value}, _path), do: value

  def require_open({:error, reason}, path) do
    :erlang.error(%File.Error{reason: reason, action: "open", path: IO.chardata_to_string(path)})
  end

  def file_modes(modes) do
    {reversed, binary} = Enum.reduce(modes, {[], true}, &file_mode/2)
    tail =
      case binary do
        true -> [:binary]
        false -> []
      end
    :lists.reverse(reversed, tail)
  end

  defp file_mode(:utf8, {options, binary}), do: {[{:encoding, :utf8} | options], binary}
  defp file_mode(:read_ahead, {options, binary}), do: {[{:read_ahead, 65536} | options], binary}
  defp file_mode(:charlist, {options, _}), do: {options, false}

  defp file_mode(:char_list, {options, _}) do
    :io.put_chars(:standard_error, "warning: the :char_list mode is deprecated, use :charlist\n")
    {options, false}
  end

  defp file_mode(mode, {options, binary}), do: {[mode | options], binary}
end
