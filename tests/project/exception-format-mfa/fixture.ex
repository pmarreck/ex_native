defmodule NativeExceptionFormatMfa do
  def main do
    show(MyModule, :run, 1)
    show(:erlang, :apply, 3)
    show(nil, :run, [])
    show(false, :call, [1, :atom, "text", {2, :ok}])
    show(:"not module", :"needs quotes?", [-1, [42], nil])
    show(A.B, :+, 2)
    show(Foo, :Upper, 0)
    show(Foo, :"foo-bar", 0)
    show(Foo, :écrire, -1)
    show(Foo, :同じ, 3)
    show(MyModule, :"-outer/2-anonfn-0-", 1)
    show(MyModule, :"-outer/2-anonfn-0-", [:value])
    show(MyModule, :"-outer/2-fun-0-", 1)
    show(MyModule, :"-outer/0-lc$^0/1-0-", 1)
    show(MyModule, :"-some outer/1-anonfn-0-", 2)
    show(MyModule, :"-parent/nonnumeric-tag-count-", 2)
    show(MyModule, :"-1-fun-0-", 1)
    show(MyModule, :"-outer/2-anonfn-too-big-", 2)
    show(MyModule, :f, :not_arity)
    show("not a module", :f, 0)
    IO.puts("completed")
  end

  defp show(module, function, arity) do
    observed =
      try do
        Exception.format_mfa(module, function, arity)
      catch
        :error, reason -> reason
      end

    IO.inspect(observed)
  end
end
