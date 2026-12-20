defmodule NativeBootstrapApplicationMetadata do
  def main do
    owner(:application_controller)
    owner(:lists)
    owner(Enum)
    owner(File)
    owner(:erlang)
    owner(NativeBootstrapApplicationMetadata)
    IO.inspect(:application.get_key(:kernel, :vsn))
    IO.inspect(Application.spec(:stdlib, :vsn))
    IO.inspect(Application.spec(:elixir, :vsn))
    IO.puts("completed")
  end

  defp owner(module) do
    IO.inspect({module, :application.get_application(module), Application.get_application(module)})

    case :application.get_application(module) do
      {:ok, app} -> IO.inspect({app, :application.get_key(app, :vsn)})
      :undefined -> :ok
      _ -> raise "unexpected application lookup result"
    end
  end
end
