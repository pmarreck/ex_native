defmodule ExNative.Native.FileError do
  @moduledoc false

  def format_error(reason), do: String.to_charlist(text(reason))

  def text(:enoent), do: "no such file or directory"
  def text(:eisdir), do: "illegal operation on a directory"
  def text(:enotdir), do: "not a directory"
  def text(:eacces), do: "permission denied"
  def text(:eperm), do: "not owner"
  def text(:eloop), do: "too many levels of symbolic links"
  def text(:einval), do: "invalid argument"
  def text(:enomem), do: "not enough memory"
  def text(:eio), do: "I/O error"
  def text(:eexist), do: "file already exists"
  def text(:enotempty), do: "directory not empty"
  def text(:enotsup), do: "operation not supported"
  def text(:ebadf), do: "bad file number"
  def text(:badarg), do: "bad argument"
  def text(:terminated), do: "the file server process is terminated"
  def text(:system_limit), do: "a system limit was hit, probably not enough ports"
  def text(reason), do: <<"unknown POSIX error: ", Atom.to_string(reason)::binary>>
end

defmodule ExNative.Std.File.Error do
  @moduledoc false

  def message(%File.Error{action: action, reason: reason, path: path}) do
    reason_text =
      case {action, reason} do
        {"remove directory", :eexist} -> "directory is not empty"
        _ -> ExNative.Native.FileError.text(reason)
      end

    shown_path = inspect(path)
    <<"could not ", action::binary, " ", shown_path::binary, ": ", reason_text::binary>>
  end
end
