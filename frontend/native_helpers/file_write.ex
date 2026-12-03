defmodule ExNative.Native.FileWrite do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :write_binary_file, 4}}

  def write(path, content), do: write(path, content, [])
  def write(path, content, modes), do: write(path, content, modes, false)

  def write(path, content, modes, public) do
    :exnative_bif.write_binary_file(path, :erlang.iolist_to_binary(content), modes, public)
  rescue
    ArgumentError -> {:error, :badarg}
  end
end
