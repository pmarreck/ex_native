defmodule EnvEntrypoint do
  def main do
    IO.inspect(Application.get_env(:native_env, :greeting))
    IO.inspect(Application.get_env(:native_env, :missing))
    IO.inspect(Application.get_env(:native_env, :missing, 7))
    IO.inspect(Application.fetch_env(:native_env, :limits))
    IO.inspect(Application.fetch_env(:native_env, :absent))
    IO.inspect(EnvHelper.settings())
    :ok = Application.put_env(:native_env, :greeting, "changed")
    IO.inspect(Application.fetch_env!(:native_env, :greeting))
    IO.inspect(Application.get_env(:native_env, :counter))
    :ok = Application.put_env(:native_env, :counter, 1)
    IO.inspect(Application.get_env(:native_env, :counter))
    IO.inspect(Application.get_env(:native_env, :mode))
    :ok = Application.put_env(:native_env, :mode, 5)
    IO.inspect(Application.get_env(:native_env, :mode))
    IO.inspect(Application.load(:native_env))
    IO.inspect(Application.load(:env_helper))
  end

  def missing do
    IO.puts("before")
    Application.fetch_env!(:native_env, :never_set)
  end
end
