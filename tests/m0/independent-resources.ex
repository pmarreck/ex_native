defmodule NativeCoreResources do
  def main do
    IO.inspect(Application.get_application(:application))
    IO.inspect(Application.get_application(:lists))
    IO.inspect(Application.get_application(Enum))
    IO.inspect(Application.get_application(:elixir_compiler))
    IO.inspect(Application.get_application(__MODULE__))
    print(:kernel, Application.spec(:kernel, :modules))
    print(:stdlib, Application.spec(:stdlib, :modules))
    print(:elixir, Application.spec(:elixir, :modules))
  end

  defp print(app, modules) do
    IO.inspect({app, Application.spec(app, :vsn), Application.spec(app, :description)})
    IO.inspect(Application.spec(app, :applications))
    IO.inspect(Application.spec(app, :mod))
    IO.inspect(Application.spec(app, :registered))
    Enum.each(modules, fn module -> IO.puts(Atom.to_string(module)) end)
  end
end
