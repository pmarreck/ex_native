defmodule ExNative.Native.File do
  @moduledoc false

  def cwd! do
    case File.cwd() do
      {:ok, path} -> path
      {:error, reason} -> fail(reason, nil, "get current working directory")
    end
  end

  def read(path), do: read(path, [])

  def read(path, options) do
    :file.read_file(IO.chardata_to_string(path), options)
  end

  def read!(path), do: read!(path, [])

  def read!(path, options) do
    case read(path, options) do
      {:ok, bytes} -> bytes
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "read file")
    end
  end

  def ls, do: ls(".")

  def ls(path) do
    case :file.list_dir(IO.chardata_to_string(path)) do
      {:ok, names} -> {:ok, Enum.map(names, &List.to_string/1)}
      {:error, _} = error -> error
    end
  end

  def ls!, do: ls!(".")

  def ls!(path) do
    case ls(path) do
      {:ok, names} -> names
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "list directory")
    end
  end

  defp fail(reason, path, action) do
    :erlang.error(%File.Error{reason: reason, path: path, action: action})
  end
end
