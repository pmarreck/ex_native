defmodule Api do
  def echo(x), do: x
end

defmodule ReceiverProbe do
  def send_to(mod), do: mod.echo(:wrong)
  def unhandled, do: :Api.no_echo_here(:unhandled)
  def suggested, do: :Api.echo(:unhandled)

  def run do
    try do
      suggested()
    rescue
      e in UndefinedFunctionError -> IO.puts(Exception.message(e))
    end
    IO.inspect(send_to(Api))
    try do
      IO.inspect(:Api.echo(IO.inspect(:direct)))
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
    try do
      IO.inspect(apply(:Api, :echo, [IO.inspect(:apply)]))
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
    try do
      args = [IO.inspect(:list)]
      IO.inspect(apply(:Api, :echo, args))
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
    try do
      IO.inspect(send_to(:Api))
    rescue
      e in UndefinedFunctionError -> IO.inspect({e.module, e.function, e.arity})
    end
  end
end
