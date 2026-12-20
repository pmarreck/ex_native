defmodule Api do
  def echo(value), do: {:elixir, value}
end

defmodule :Api do
  def echo(value), do: {:raw, value}
end

defmodule BothIdentity do
  def call(mod), do: mod.echo(:passed)
  def run do
    IO.inspect({Api.echo(:a), :Api.echo(:b)})
    IO.inspect({call(Api), call(:Api)})
    IO.inspect({apply(Api, :echo, [:a]), apply(:Api, :echo, [:b])})
    real = &Api.echo/1
    raw = &:Api.echo/1
    IO.inspect({real == raw, real.(:a), raw.(:b)})
    IO.inspect({Function.info(real, :module), Function.info(raw, :module)})
    IO.inspect({function_exported?(Api, :echo, 1), function_exported?(:Api, :echo, 1)})
  end
end
