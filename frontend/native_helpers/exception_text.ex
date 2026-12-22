defmodule ExNative.Std.Exception do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  def format_stacktrace(trace) when is_list(trace) do
    case trace do
      [] -> "\n"
      _ ->
        entries = Enum.map_join(trace, "\n    ", &format_stacktrace_entry/1)
        <<"    ", entries::binary, ?\n>>
    end
  end

  def format_stacktrace(nil) do
    {:current_stacktrace, trace} = Process.info(self(), :current_stacktrace)
    format_stacktrace(Enum.drop(trace, 3))
  end

  def format_stacktrace_entry({module, :__MODULE__, 0, location}) do
    <<format_location(location)::binary, Kernel.inspect(module)::binary, " (module)">>
  end

  def format_stacktrace_entry({_module, :__MODULE__, 1, location}),
    do: <<format_location(location)::binary, "(module)">>

  def format_stacktrace_entry({_module, :__FILE__, 1, location}),
    do: <<format_location(location)::binary, "(file)">>

  def format_stacktrace_entry({module, function, arity, location}) do
    <<application_prefix(module)::binary, format_location(location)::binary,
      format_mfa(module, function, arity)::binary>>
  end

  def format_stacktrace_entry({function, arity, location}),
    do: <<format_location(location)::binary, format_fa(function, arity)::binary>>

  def format_fa(function, arity)
      when :erlang.andalso(is_function(function), :erlang.orelse(is_integer(arity), is_list(arity))) do
    <<Kernel.inspect(function)::binary, argument_text(arity)::binary>>
  end

  defp format_location(location) when is_list(location) do
    format_file_line_column(
      coordinate(Keyword.get(location, :file)),
      coordinate(Keyword.get(location, :line)),
      coordinate(Keyword.get(location, :column)),
      " "
    )
  end

  # Native stack locations also contain :error_info maps. They share
  # storage with the coordinates but are never themselves coordinates.
  defp coordinate(value) when is_list(value), do: value
  defp coordinate(value) when is_binary(value), do: value
  defp coordinate(value) when is_integer(value), do: value
  defp coordinate(value) when is_float(value), do: value
  defp coordinate(value) when is_atom(value), do: value
  defp coordinate(_), do: :erlang.error(:badarg)

  defp application_prefix(module) do
    case :application.get_application(module) do
      {:ok, application} ->
        name = Atom.to_string(application)
        case :application.get_key(application, :vsn) do
          {:ok, version} when is_list(version) ->
            <<?(, name::binary, ?\s, List.to_string(version)::binary, ?), ?\s>>

          _ ->
            <<?(, name::binary, ?), ?\s>>
        end

      :undefined ->
        ""
    end
  end


  def format_file_line(file, line), do: format_file_line(file, line, "")

  def format_file_line(file, line, suffix), do: format_file_line_column(file, line, nil, suffix)

  def format_file_line_column(file, line, column),
    do: format_file_line_column(file, line, column, "")

  def format_file_line_column(nil, _line, _column, _suffix), do: ""

  def format_file_line_column(file, line, column, suffix) do
    location = location_coordinates(line, column)
    <<String.Chars.to_string(file)::binary, ?:, location::binary, String.Chars.to_string(suffix)::binary>>
  end

  defp location_coordinates(nil, _column), do: ""
  defp location_coordinates(line, _column) when line == 0, do: ""
  defp location_coordinates(line, nil), do: <<String.Chars.to_string(line)::binary, ?:>>
  defp location_coordinates(line, column) when column == 0, do: location_coordinates(line, nil)

  defp location_coordinates(line, column),
    do: <<String.Chars.to_string(line)::binary, ?:, String.Chars.to_string(column)::binary, ?:>>


  def format_mfa(module, function, arity)
      when :erlang.andalso(
             :erlang.andalso(is_atom(module), is_atom(function)),
             :erlang.orelse(is_integer(arity), is_list(arity))
           ) do
    :exnative_bif.mfa_text(module, function, argument_text(arity))
  end

  defp argument_text(arity) when is_integer(arity) do
    digits = Integer.to_string(arity)
    <<?/, digits::binary>>
  end

  defp argument_text(arguments) when is_list(arguments) do
    text = Enum.map_join(arguments, ", ", &Kernel.inspect/1)
    <<?(, text::binary, ?)>>
  end
end
