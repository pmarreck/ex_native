defmodule ExNative.Native.File do
  @moduledoc false

  def read(path), do: read(path, [])

  def read(path, options) do
    :file.read_file(IO.chardata_to_string(path), options)
  end
end
