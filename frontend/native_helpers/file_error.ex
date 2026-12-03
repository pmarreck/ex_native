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
  def text(:exdev), do: "cross-device link"
  def text(:erofs), do: "read-only file system"
  def text(:enospc), do: "no space left on device"
  def text(:enotempty), do: "directory not empty"
  def text(:enotsup), do: "operation not supported"
  def text(:ebadf), do: "bad file number"
  def text(:badarg), do: "bad argument"
  def text(:terminated), do: "the file server process is terminated"
  def text(:system_limit), do: "a system limit was hit, probably not enough ports"
  def text(reason), do: <<"unknown POSIX error: ", Atom.to_string(reason)::binary>>

  def path_message(action, reason, source, destination, on) do
    reason_text = text(reason)
    location =
      case on do
        "" -> ""
        name -> <<". ", name::binary>>
      end
    from = inspect(source)
    to = inspect(destination)
    <<"could not ", action::binary, " from ", from::binary, " to ", to::binary,
      location::binary, ": ", reason_text::binary>>
  end
end

defmodule ExNative.Std.File.LinkError do
  @moduledoc false

  def message(%File.LinkError{action: action, reason: reason, existing: existing, new: new}) do
    reason_text = ExNative.Native.FileError.text(reason)
    shown_new = inspect(new)
    shown_existing = inspect(existing)
    <<"could not ", action::binary, " from ", shown_new::binary, " to ", shown_existing::binary,
      ": ", reason_text::binary>>
  end
end

defmodule ExNative.Std.File.CopyError do
  @moduledoc false

  def message(%File.CopyError{
        action: action,
        reason: reason,
        source: source,
        destination: destination,
        on: on
      }) do
    ExNative.Native.FileError.path_message(action, reason, source, destination, on)
  end
end

defmodule ExNative.Std.File.RenameError do
  @moduledoc false

  def message(%File.RenameError{
        action: action,
        reason: reason,
        source: source,
        destination: destination,
        on: on
      }) do
    ExNative.Native.FileError.path_message(action, reason, source, destination, on)
  end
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
