defmodule ExNative.Native.FileInfo do
  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :file_info, 3}}

  def read_file_info(path), do: read_file_info(path, [])
  def read_file_info(path, options), do: read_info(path, options, :local, true)

  def read_link_info(path), do: read_link_info(path, [])
  def read_link_info(path, options), do: read_info(path, options, :local, false)

  def stat(path), do: stat(path, [])
  def stat(path, options), do: file_stat(path, options, true)

  def lstat(path), do: lstat(path, [])
  def lstat(path, options), do: file_stat(path, options, false)

  def stat!(path), do: stat!(path, [])
  def stat!(path, options), do: file_stat!(path, options, true)

  def lstat!(path), do: lstat!(path, [])
  def lstat!(path, options), do: file_stat!(path, options, false)

  defp read_info(path, options, default_time, follow) do
    time = :proplists.get_value(:time, options, default_time)
    :exnative_bif.file_info(path, time, follow)
  end

  defp file_stat(path, options, follow) do
    case read_info(IO.chardata_to_string(path), options, :universal, follow) do
      {:ok, info} -> {:ok, from_record(info)}
      {:error, _} = error -> error
    end
  end

  defp file_stat!(path, options, follow) do
    case file_stat(path, options, follow) do
      {:ok, info} -> info
      {:error, reason} ->
        :erlang.error(%File.Error{
          reason: reason,
          action: "read file stats",
          path: IO.chardata_to_string(path)
        })
    end
  end

  def from_record({:file_info, size, type, access, atime, mtime, ctime, mode, links,
                   major_device, minor_device, inode, uid, gid}) do
    %File.Stat{
      size: size,
      type: type,
      access: access,
      atime: atime,
      mtime: mtime,
      ctime: ctime,
      mode: mode,
      links: links,
      major_device: major_device,
      minor_device: minor_device,
      inode: inode,
      uid: uid,
      gid: gid
    }
  end

  def to_record(%File.Stat{} = info) do
    {:file_info, info.size, info.type, info.access, info.atime, info.mtime, info.ctime,
     info.mode, info.links, info.major_device, info.minor_device, info.inode, info.uid, info.gid}
  end
end
