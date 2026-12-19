defmodule Api do
  def echo(x), do: {:actual, x}
end

defmodule CaptureIdentity do
  def run do
    real = &Api.echo/1
    raw = &:Api.echo/1
    generated = :erlang.make_fun(:Api, :echo, 1)
    IO.inspect({real == raw, raw == generated, real === generated})
    IO.inspect({Function.info(real, :module), Function.info(raw, :module)})
    IO.inspect(real.(:ok))
    IO.inspect(real == :erlang.make_fun(Api, :echo, 1))
    try do
      IO.inspect((IO.inspect(:callee); raw).(IO.inspect(:direct)))
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
  end
end
