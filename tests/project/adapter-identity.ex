defmodule :Api do
  def echo(value), do: value
end

defmodule AdapterIdentity do
  defp check(fun) do
    IO.inspect(fun.())
  rescue
    e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
  end

  defp print_to(mod), do: mod.puts(IO.inspect(:forwarded))
  defp test_with(mod), do: mod.is_atom(IO.inspect(:forwarded))
  defp echo_with(mod), do: mod.echo(IO.inspect(:forwarded))

  def run do
    IO.puts("real")
    print = &:IO.puts/1
    test = &:"Elixir.erlang".is_atom/1
    IO.inspect({(&IO.puts/1) == print, Function.info(print, :module)})
    IO.inspect({(&:erlang.is_atom/1) == test, Function.info(test, :module)})
    check(fn -> :IO.puts(IO.inspect(:direct)) end)
    check(fn -> print_to(:IO) end)
    check(fn -> apply(:IO, :puts, [IO.inspect(:apply)]) end)
    check(fn -> print.(IO.inspect(:capture)) end)
    check(fn -> :"Elixir.erlang".is_atom(IO.inspect(:direct)) end)
    check(fn -> test_with(:"Elixir.erlang") end)
    check(fn -> apply(:"Elixir.erlang", :is_atom, [IO.inspect(:apply)]) end)
    check(fn -> test.(IO.inspect(:capture)) end)
    check(fn -> :Api.echo(:ok) end)
    check(fn -> Api.echo(IO.inspect(:direct)) end)
    check(fn -> echo_with(Api) end)
    check(fn -> apply(Api, :echo, [IO.inspect(:apply)]) end)
  end
end
