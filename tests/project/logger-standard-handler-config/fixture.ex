defmodule NativeLoggerStandardHandlerConfig do
  def main do
    devices()
    files()
    updates()
    IO.puts("completed")
  end

  defp devices do
    compare(:default_device, :logger_std_h.check_config(:native, :set, :undefined, %{}),
      {:ok, %{type: :standard_io, filesync_repeat_interval: :no_repeat}})
    compare(:stderr, :logger_std_h.check_config(:native, :set, :undefined, %{type: :standard_error}),
      {:ok, %{type: :standard_error, filesync_repeat_interval: :no_repeat}})
    compare(:named_device, :logger_std_h.check_config(:native, :set, :undefined, %{type: {:device, :console}}),
      {:ok, %{type: {:device, :console}, filesync_repeat_interval: :no_repeat}})
    compare(:invalid_device, :logger_std_h.check_config(:native, :set, :undefined, %{type: :invalid}),
      {:error, {:invalid_config, :logger_std_h, %{type: :invalid}}})
    compare(:invalid_device_field, :logger_std_h.check_config(:native, :set, :undefined,
      %{type: :standard_io, file_check: 0}), {:error, {:invalid_config, :logger_std_h, %{file_check: 0}}})
  end

  defp files do
    compare(:default_path, :logger_std_h.check_config(:native, :set, :undefined, %{type: :file}),
      {:ok, file_options("native")})
    compare(:relative_path, :logger_std_h.check_config(:native, :set, :undefined,
      %{file: String.to_charlist("relative")}), {:ok, file_options("relative")})
    compare(:file_tuple, :logger_std_h.check_config(:native, :set, :undefined,
      %{type: {:file, String.to_charlist("alternate"), [:exclusive, {:delayed_write, 100, 10}]}}),
      {:ok, Map.put(file_options("alternate"), :modes, [:raw, :exclusive, {:delayed_write, 100, 10}])})
    compare(:binary_filename, :logger_std_h.check_config(:native, :set, :undefined, %{type: {:file, "binary"}}),
      {:error, {:invalid_config, :logger_std_h, %{file: path("binary")}}})
    compare(:invalid_size, :logger_std_h.check_config(:native, :set, :undefined, %{type: :file, max_no_bytes: 0}),
      {:error, {:invalid_config, :logger_std_h, %{max_no_bytes: 0}}})
    compare(:invalid_count, :logger_std_h.check_config(:native, :set, :undefined, %{type: :file, max_no_files: -1}),
      {:error, {:invalid_config, :logger_std_h, %{max_no_files: -1}}})
    compare(:invalid_compression, :logger_std_h.check_config(:native, :set, :undefined,
      %{type: :file, compress_on_rotate: :invalid}), {:error, {:invalid_config, :logger_std_h, %{compress_on_rotate: :invalid}}})
    compare(:invalid_interval, :logger_std_h.check_config(:native, :set, :undefined, %{type: :file, file_check: -1}),
      {:error, {:invalid_config, :logger_std_h, %{file_check: -1}}})
  end

  defp updates do
    installed = Map.merge(file_options("native"), %{file_check: 18, max_no_files: 3})
    compare(:update_retains_fields, :logger_std_h.check_config(:native, :update, installed, %{max_no_bytes: 50}),
      {:ok, Map.put(installed, :max_no_bytes, 50)})
    compare(:set_resets_defaults, :logger_std_h.check_config(:native, :set, installed, %{max_no_bytes: 50}),
      {:ok, Map.put(file_options("native"), :max_no_bytes, 50)})

    fixed = Map.take(installed, [:type, :file, :modes])
    compare(:fixed_type, :logger_std_h.check_config(:native, :update, installed, %{type: :standard_error}),
      {:error, {:illegal_config_change, :logger_std_h, fixed, Map.put(fixed, :type, :standard_error)}})
    compare(:fixed_path, :logger_std_h.check_config(:native, :update, installed, %{file: String.to_charlist("other")}),
      {:error, {:illegal_config_change, :logger_std_h, fixed, Map.put(fixed, :file, String.to_charlist(path("other")))}})
    compare(:fixed_modes, :logger_std_h.check_config(:native, :update, installed, %{modes: [:append]}),
      {:error, {:illegal_config_change, :logger_std_h, fixed, Map.put(fixed, :modes, [:append])}})
  end

  defp file_options(name) do
    %{
      type: :file, file: String.to_charlist(path(name)), modes: [:delayed_write, :raw, :append],
      file_check: 0, max_no_files: 0, max_no_bytes: :infinity, compress_on_rotate: false
    }
  end

  defp path(name), do: <<File.cwd!()::binary, ?/, name::binary>>

  defp compare(label, actual, expected) do
    case actual === expected do
      true -> IO.inspect({label, true})
      false -> :erlang.error({:different_configuration, label})
    end
  end
end
