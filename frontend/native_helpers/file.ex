defmodule ExNative.Native.File do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :delete_writable_file, 1}}
  @compile {:no_warn_undefined, {ExNative.Native.FileWrite, :write, 4}}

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

  def mkdir(path), do: :file.make_dir(IO.chardata_to_string(path))

  def mkdir!(path) do
    case mkdir(path) do
      :ok -> :ok
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "make directory")
    end
  end

  def rmdir(path), do: :file.del_dir(IO.chardata_to_string(path))

  def rmdir!(path) do
    case rmdir(path) do
      :ok -> :ok
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "remove directory")
    end
  end

  def rm(path), do: :exnative_bif.delete_writable_file(IO.chardata_to_string(path))

  def rm!(path) do
    case rm(path) do
      :ok -> :ok
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "remove file")
    end
  end

  def write(path, content), do: write(path, content, [])

  def write(path, content, modes) do
    ExNative.Native.FileWrite.write(IO.chardata_to_string(path), content, modes, true)
  end

  def write!(path, content), do: write!(path, content, [])

  def write!(path, content, modes) do
    case write(path, content, modes) do
      :ok -> :ok
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "write to file")
    end
  end

  def read_link(path) do
    case :file.read_link(IO.chardata_to_string(path)) do
      {:ok, target} -> {:ok, IO.chardata_to_string(target)}
      {:error, _} = error -> error
    end
  end

  def read_link!(path) do
    case read_link(path) do
      {:ok, target} -> target
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "read link")
    end
  end

  def ln(existing, new), do: :file.make_link(IO.chardata_to_string(existing), IO.chardata_to_string(new))

  def ln!(existing, new) do
    case ln(existing, new) do
      :ok -> :ok
      {:error, reason} -> link_failure(reason, existing, new, "create hard link")
    end
  end

  def ln_s(existing, new), do: :file.make_symlink(IO.chardata_to_string(existing), IO.chardata_to_string(new))

  def ln_s!(existing, new) do
    case ln_s(existing, new) do
      :ok -> :ok
      {:error, reason} -> link_failure(reason, existing, new, "create symlink")
    end
  end

  defp link_failure(reason, existing, new, action) do
    :erlang.error(%File.LinkError{
      reason: reason,
      existing: IO.chardata_to_string(existing),
      new: IO.chardata_to_string(new),
      action: action
    })
  end

  def cd(path), do: :file.set_cwd(IO.chardata_to_string(path))

  def cd!(path) do
    case cd(path) do
      :ok -> :ok
      {:error, reason} -> fail(reason, IO.chardata_to_string(path), "set current working directory to")
    end
  end

  def cd!(path, function) do
    case cwd!() do
      old when is_binary(old) ->
        cd!(path)
        try do
          function.()
        after
          cd!(old)
        end
    end
  end

  def exists?(path), do: exists?(path, [])

  def exists?(path, options) do
    case :elixir_utils.read_file_type(IO.chardata_to_string(path), options) do
      {:ok, _} -> true
      {:error, _} -> false
    end
  end

  def dir?(path), do: dir?(path, [])

  def dir?(path, options) do
    :elixir_utils.read_file_type(IO.chardata_to_string(path), options) === {:ok, :directory}
  end

  def regular?(path), do: regular?(path, [])

  def regular?(path, options) do
    :elixir_utils.read_file_type(IO.chardata_to_string(path), options) === {:ok, :regular}
  end

  def copy(source, destination), do: copy(source, destination, :infinity)

  def copy(source, destination, count) do
    :file.copy(IO.chardata_to_string(source), IO.chardata_to_string(destination), count)
  end

  def copy!(source, destination), do: copy!(source, destination, :infinity)

  def copy!(source, destination, count) do
    case copy(source, destination, count) do
      {:ok, copied} -> copied
      {:error, reason} ->
        :erlang.error(%File.CopyError{
          reason: reason,
          source: IO.chardata_to_string(source),
          destination: IO.chardata_to_string(destination),
          action: "copy"
        })
    end
  end

  def rename(source, destination) do
    :file.rename(IO.chardata_to_string(source), IO.chardata_to_string(destination))
  end

  def rename!(source, destination) do
    case rename(source, destination) do
      :ok -> :ok
      {:error, reason} ->
        :erlang.error(%File.RenameError{
          reason: reason,
          source: IO.chardata_to_string(source),
          destination: IO.chardata_to_string(destination),
          action: "rename"
        })
    end
  end

  defp fail(reason, path, action) do
    :erlang.error(%File.Error{reason: reason, path: path, action: action})
  end
end
