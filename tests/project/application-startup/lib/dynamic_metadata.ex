defmodule NativeAppStartup.DynamicMetadata do
  def main do
    Application.load(:native_app_startup)
    Application.load(:native_app_dep)
    [selected] = System.argv()
    {app, module} = select(selected)
    print_metadata(app, module)
    :ok = Application.unload(:native_app_startup)
    print_metadata(app, module)
    IO.puts("completed")
  end

  defp select("project"), do: {:native_app_startup, NativeAppStartup.Boot}
  defp select("dependency"), do: {:native_app_dep, NativeAppStartup.Dependency}
  defp select("missing"), do: {:missing_application, :missing_module}

  defp print_metadata(app, module) do
    IO.inspect({:spec, Application.spec(app, :vsn), :application.get_key(app, :vsn)})
    IO.inspect({:owner, Application.get_application(module), :application.get_application(module)})

    case :application.get_application(module) do
      {:ok, owner} -> IO.inspect({:owner_version, :application.get_key(owner, :vsn)})
      :undefined -> IO.inspect(:unowned)
    end
  end
end
