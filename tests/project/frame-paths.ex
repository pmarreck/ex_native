defmodule FrameProvider do
  defmacro __using__(_) do
    quote location: :keep do
      def kept do
        IO.inspect({:kept, __ENV__.file})
        raise "kept"
      end
    end
  end
end

defmodule FramePaths do
  use FrameProvider

  @file __ENV__.file
  def attributed do
    IO.inspect({:attributed, __ENV__.file})
    raise "attributed"
  end

  def run do
    try do
      kept()
    rescue
      RuntimeError ->
        [{__MODULE__, :kept, 0, info} | _] = __STACKTRACE__
        IO.inspect({:kept, info[:file], info[:line]})
    end

    try do
      attributed()
    rescue
      RuntimeError ->
        [{__MODULE__, :attributed, 0, info} | _] = __STACKTRACE__
        IO.inspect({:attributed, info[:file], info[:line]})
    end
  end
end
