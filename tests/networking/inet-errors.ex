# The text of errors and the name of the system. Neither needs a socket, so
# both targets have them.
defmodule NativeInetErrors do
  # All that OTP has a message for, and what else its sockets answer.
  @reasons ~w(e2big eacces eaddrinuse eaddrnotavail eadv eafnosupport eagain ealign ealready)a ++
             ~w(ebade ebadf ebadfd ebadmsg ebadr ebadrpc ebadrqc ebadslt ebfont ebusy echild)a ++
             ~w(echrng ecomm econnaborted econnrefused econnreset edeadlk edeadlock)a ++
             ~w(edestaddrreq edirty edom edotdot edquot eduppkg eexist efault efbig ehostdown)a ++
             ~w(ehostunreach eidrm einit einprogress eintr einval eio eisconn eisdir eisnam)a ++
             ~w(eftype elbin el2hlt el2nsync el3hlt el3rst elibacc elibbad elibexec elibmax)a ++
             ~w(elibscn elnrng eloop emfile emlink emsgsize emultihop enametoolong enavail)a ++
             ~w(enet enetdown enetreset enetunreach enfile enoano enobufs enocsi enodata)a ++
             ~w(enodev enoent enoexec enolck enolink enomem enomsg enonet enopkg enoprotoopt)a ++
             ~w(enospc enosr enostr enosym enosys enotblk enotconn enotdir enotempty enotnam)a ++
             ~w(enotsock enotsup enotty enotuniq enxio eopnotsupp eoverflow eperm)a ++
             ~w(epfnosupport epipe eproclim eprocunavail eprogmismatch eprogunavail eproto)a ++
             ~w(eprotonosupport eprototype erange erefused eremchg eremdev eremote eremoteio)a ++
             ~w(eremoterelease erofs erpcmismatch erremote eshutdown esocktnosupport espipe)a ++
             ~w(esrch esrmnt estale esuccess etime etimedout etoomanyrefs etxtbsy euclean)a ++
             ~w(eunatch eusers eversion ewouldblock exdev exfull nxdomain exbadport exbadseq)a ++
             ~w(system_limit closed timeout not_owner badarg terminated enoerror EINVAL ok)a ++
             [nil, :"", :"two words", :Zoë]

  def main do
    for reason <- @reasons, do: IO.puts("#{reason}: #{:inet.format_error(reason)}")
    # OTP makes a charlist of bytes, not of characters.
    IO.inspect({:inet.format_error(:epipe), :inet.format_error(:Zoë)})
    computed()
    other_terms()
    host_name()
  end

  # Neither call reaches the other's code or that of the network.
  def error_only, do: IO.inspect(:inet.format_error(:closed))
  def name_only, do: IO.inspect(:inet.gethostname() != {:ok, []})

  # A reason that only the program knows.
  defp computed do
    for name <- ["econn" <> "reset", "e" <> "2big", "e2" <> "bigger"] do
      IO.puts(connect_error(String.to_atom(name)))
    end
  end

  defp connect_error(reason) when is_atom(reason),
    do: "cannot connect: " <> List.to_string(:inet.format_error(reason))

  defp other_terms do
    for term <- [1, "einval", ~c"einval", {:error, :einval}, [], [:einval], :einval] do
      IO.inspect({term, attempt(term)})
    end
  end

  defp attempt(term) do
    :inet.format_error(term)
  rescue
    error in ArgumentError -> {:raised, Exception.message(error)}
  end

  defp host_name do
    {:ok, name} = :inet.gethostname()
    IO.inspect(name)
    IO.inspect({Enum.member?(name, ?.), name == [], name == elem(:inet.gethostname(), 1)})

    IO.puts(
      case :inet.gethostname() do
        {:ok, name} -> "This is #{name}."
        _ -> "It has no name."
      end
    )
  end
end
