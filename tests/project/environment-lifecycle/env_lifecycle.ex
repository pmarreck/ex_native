defmodule EnvLifecycle do
  def main do
    IO.inspect(Application.load(:env_helper))
    IO.inspect(Application.get_env(:env_helper, :level))
    IO.inspect(Application.get_env(:env_helper, :runtime_only))
    IO.inspect(Application.spec(:env_helper, :vsn))
    :ok = Application.put_all_env([env_helper: [level: "persistent", kept: :saved]], persistent: true)
    :ok = Application.put_env(:env_helper, :mode, :live_only)
    :ok = :application.set_env(:env_helper, :ephemeral, 7, :infinity)
    IO.inspect(snapshot())

    IO.inspect(:application.unload(:env_helper))
    IO.inspect(Application.unload(:env_helper))
    IO.inspect(snapshot())
    IO.inspect(:application.get_key(:env_helper, :env))
    IO.inspect(:application.get_all_key(:env_helper))
    IO.inspect(Application.spec(:env_helper, :vsn))
    IO.inspect(Application.get_application(EnvHelper))

    :ok = :application.set_env(:env_helper, :mode, :overlap)
    :ok = :application.set_env(:env_helper, :written_after_unload, :retained_until_unload)
    IO.inspect(:application.load(:env_helper))
    IO.inspect(Application.spec(:env_helper, :vsn))
    IO.inspect(Application.get_application(EnvHelper))
    IO.inspect(snapshot())
    IO.inspect(Application.load(:env_helper))

    :ok = :application.unset_env(:env_helper, :level, persistent: true)
    :ok = Application.delete_env(:env_helper, :kept, persistent: false)
    IO.inspect(snapshot())
    :ok = Application.unload(:env_helper)
    :ok = Application.load(:env_helper)
    IO.inspect(snapshot())

    :ok = Application.delete_env(:env_helper, :runtime_only, persistent: true)
    :ok = :application.set_env([env_helper: [mode: :persistent_raw]], persistent: true)
    :ok = Application.put_env(:env_helper, :level, 5, persistent: true)
    :ok = Application.unload(:env_helper)
    :ok = Application.load(:env_helper)
    IO.inspect(snapshot())

    IO.inspect(Application.spec(:native_env, :included_applications))
    IO.inspect(Application.unload(:native_env))
    IO.inspect({Application.spec(:env_helper, :vsn), snapshot()})
    IO.inspect(Application.load(:native_env))
    IO.inspect({Application.spec(:env_helper, :vsn), snapshot()})
    IO.puts("complete")
  end

  def actor_main do
    main()
    caller = self()
    worker = spawn(fn ->
      :ok = Application.unload(:env_helper)
      :ok = :application.set_env(:env_helper, :level, 9, persistent: true)
      send(caller, {:unloaded, self()})
    end)

    receive do
      {:unloaded, ^worker} -> :ok
    end

    IO.inspect(Application.spec(:env_helper, :vsn))
    IO.inspect(snapshot())
    IO.inspect(Application.ensure_all_started(:env_helper))
    IO.inspect(Application.spec(:env_helper, :vsn))
    IO.inspect(snapshot())
    IO.inspect(Application.unload(:env_helper))
    IO.puts("actor complete")
  end

  defp snapshot do
    Enum.sort(Application.get_all_env(:env_helper))
  end
end
