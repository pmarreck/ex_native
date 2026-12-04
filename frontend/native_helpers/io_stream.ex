defmodule ExNative.Std.Enumerable.IO.Stream do
  @moduledoc false

  def reduce(%IO.Stream{device: device, raw: raw, line_or_bytes: width}, command, reducer) do
    source = Stream.resource(fn -> device end, fn current -> read_one(current, raw, width) end, fn _ -> :ok end)
    Enumerable.reduce(source, command, reducer)
  end

  def count(_stream), do: {:error, Enumerable.IO.Stream}
  def member?(_stream, _item), do: {:error, Enumerable.IO.Stream}
  def slice(_stream), do: {:error, Enumerable.IO.Stream}

  defp read_one(device, true, width), do: next(IO.binread(device, width), device)
  defp read_one(device, false, width), do: next(IO.read(device, width), device)

  defp next(:eof, device), do: {:halt, device}
  defp next({:error, reason}, _device), do: :erlang.error(%IO.StreamError{reason: reason})
  defp next(data, device), do: {[data], device}
end

defmodule ExNative.Std.Collectable.IO.Stream do
  @moduledoc false

  def into(%IO.Stream{device: device, raw: raw} = stream) do
    {:ok,
     fn
       :ok, {:cont, item} -> write_one(device, raw, item)
       :ok, _command -> stream
     end}
  end

  defp write_one(device, true, item), do: IO.binwrite(device, item)
  defp write_one(device, false, item), do: IO.write(device, item)
end

defmodule ExNative.Std.IO.StreamError do
  @moduledoc false

  def message(%IO.StreamError{reason: reason}),
    do: <<"error during streaming: "::binary, inspect(reason)::binary>>
end
