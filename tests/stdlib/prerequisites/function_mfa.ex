defmodule NativeFunMfaContract do
  def main do
    IO.inspect({:remote_elixir, :erlang.fun_info_mfa(&__MODULE__.passthrough/1)})
    IO.inspect({:local, :erlang.fun_info_mfa(&local/1)})
    IO.inspect({:remote_erlang, :erlang.fun_info_mfa(&:erlang.length/1)})
    IO.inspect({:captured, :erlang.fun_info_mfa(anonymous(:captured))})
    IO.inspect({:no_captures, :erlang.fun_info_mfa(closed())})
    IO.inspect({:union, :erlang.fun_info_mfa(choose(visible_choice(:elixir)))})
    IO.inspect({:union, :erlang.fun_info_mfa(choose(visible_choice(:erlang)))})
    IO.inspect({:wrong_argument, raw_error(:invalid)})
    identity = &Function.identity/1
    IO.inspect({:identity, Function.identity(visible_choice(:once)), identity.({:ok, 42})})
    IO.inspect({:identity_info, :erlang.fun_info_mfa(identity)})
    identity_fields()
    named_captures()
    IO.puts("completed")
  end

  def passthrough(value), do: value
  defp local(value), do: value
  defp anonymous(value), do: fn other -> {value, other} end
  defp closed, do: fn -> :ok end

  defp visible_choice(value) do
    IO.inspect({:evaluated_argument, value})
    value
  end

  defp choose(:elixir), do: &__MODULE__.passthrough/1
  defp choose(:erlang), do: &:erlang.length/1

  defp identity_fields do
    remote = &:erlang.length/1
    local = &local/1
    closure = anonymous(:metadata)
    IO.inspect({:external_fields, :erlang.fun_info(remote, :module),
      Function.info(remote, :name), Function.info(remote, :arity), Function.info(remote, :type)})
    IO.inspect({:local_fields, Function.info(local, :module), :erlang.fun_info(local, :name),
      :erlang.fun_info(local, :arity), :erlang.fun_info(local, :type)})
    IO.inspect({:closure_fields, :erlang.fun_info(closure, :module), Function.info(closure, :name),
      :erlang.fun_info(closure, :arity), Function.info(closure, :type)})
    info = &Function.info/2
    IO.inspect({:captured_info, info.(remote, :name)})
    IO.inspect({:applied_info, call_info(Function, :info, closure)})
    IO.inspect({:raw_info_argument, bad_field_argument(:invalid)})
  end

  defp call_info(module, name, function), do: :erlang.apply(module, name, [function, :module])

  defp named_captures do
    public = public_capture(Function, :capture)
    direct = forwarded_capture(__MODULE__, :passthrough)
    unloaded = :erlang.make_fun(:absent_module, :worker, 255)
    IO.inspect({:public_capture, Function.info(public, :type), public.(:public)})
    IO.inspect({:direct_capture, :erlang.fun_info_mfa(direct), direct.(:direct)})
    IO.inspect({:unloaded_capture, :erlang.fun_info_mfa(unloaded)})
    IO.inspect({:invalid_capture, invalid_capture(:negative), invalid_capture(:too_large),
      invalid_capture(:wrong_module)})
  end

  defp public_capture(module, name), do: :erlang.apply(module, name, [__MODULE__, :passthrough, 1])
  defp forwarded_capture(module, name), do: :erlang.make_fun(module, name, 1)

  defp invalid_capture(input) do
    case input do
      :negative -> :erlang.make_fun(__MODULE__, :passthrough, -1)
      :too_large -> :erlang.make_fun(__MODULE__, :passthrough, 256)
      :wrong_module -> :erlang.make_fun({:not, :atom}, :passthrough, 1)
      _ -> :erlang.error(:invalid_fixture)
    end
  catch
    :error, reason -> reason
  end

  defp bad_field_argument(value) do
    _ = :erlang.fun_info(value, :type)
    :unexpected_success
  catch
    :error, reason -> reason
  end

  defp raw_error(value) do
    _ = :erlang.fun_info_mfa(value)
    :unexpected_success
  catch
    :error, reason -> reason
  end
end
