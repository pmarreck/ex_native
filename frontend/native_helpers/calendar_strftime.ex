defmodule ExNative.Native.CalendarStrftimeOptions do
  @moduledoc false

  def normalize(enumerable) do
    result = Enumerable.reduce(enumerable, {:cont, %{}}, &put_option/2)
    elem(result, 1)
  end

  defp put_option({key, value}, options) do
    case allowed?(key) do
      true -> {:cont, Map.put(options, key, value)}
      false ->
        message = <<"unknown option ", Kernel.inspect(key)::binary, " given to Calendar.strftime/3">>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  defp allowed?(key) do
    :erlang.is_map_key(key, %{preferred_date: true, preferred_time: true, preferred_datetime: true,
      am_pm_names: true, month_names: true, day_of_week_names: true, abbreviated_month_names: true,
      abbreviated_day_of_week_names: true, preferred_date_invoked: true, preferred_time_invoked: true,
      preferred_datetime_invoked: true})
  end

  def name(options, key, input, value) do
    case :maps.find(key, options) do
      {:ok, formatter} -> invoke_formatter(formatter, input, value)
      :error -> default_name(key, input)
    end
  end

  defp invoke_formatter(formatter, label, value) do
    case formatter do
      callback when is_function(callback, 1) -> callback.(label)
      callback when is_function(callback, 2) -> callback.(label, value)
      invalid ->
        message = <<"formatter functions must be of arity 1 or 2, got: ", Kernel.inspect(invalid)::binary>>
        :erlang.error(ArgumentError.exception(message))
    end
  end

  defp default_name(:am_pm_names, :am), do: "am"
  defp default_name(:am_pm_names, :pm), do: "pm"

  defp default_name(:month_names, month) when is_integer(month) do
    elem({"January", "February", "March", "April", "May", "June", "July", "August",
      "September", "October", "November", "December"}, month - 1)
  end

  defp default_name(:abbreviated_month_names, month) when is_integer(month) do
    elem({"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"}, month - 1)
  end

  defp default_name(:day_of_week_names, day) when is_integer(day) do
    elem({"Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"}, day - 1)
  end

  defp default_name(:abbreviated_day_of_week_names, day) when is_integer(day) do
    elem({"Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"}, day - 1)
  end
end

defmodule ExNative.Native.CalendarStrftime do
  @moduledoc false
  alias ExNative.Native.CalendarStrftimeOptions, as: Options

  def format(value, pattern), do: format(value, pattern, [])

  def format(value, pattern, options) when :erlang.andalso(is_map(value), is_binary(pattern)) do
    {reversed, _count} = scan(pattern, value, Options.normalize(options), 0, [], 0)
    :erlang.iolist_to_binary(:lists.reverse(reversed))
  end

  @spec scan(binary(), map(), map(), non_neg_integer(), [binary()], non_neg_integer()) ::
          {[binary()], non_neg_integer()}
  defp scan("", _value, _options, _active, pieces, count), do: {pieces, count}

  defp scan(<<"%", rest::binary>>, value, options, active, pieces, count) do
    case modifiers(rest, -1, :default) do
      {-1, _, _, invalid} ->
        :erlang.error(ArgumentError.exception(invalid_directive(invalid)))

      {-2, _, _, _} ->
        :erlang.error(ArgumentError.exception("invalid strftime format: width must be at most 1024"))

      {directive, width, padding, tail} ->
        piece = render(directive, value, options, active, width, padding)
        scan(tail, value, options, active, [piece | pieces], count + 1)
    end
  end

  defp scan(<<byte, rest::binary>>, value, options, active, pieces, count) do
    scan(rest, value, options, active, [<<byte>> | pieces], count + 1)
  end

  @spec modifiers(binary(), integer(), atom()) ::
          {integer(), integer(), atom(), binary()}
  defp modifiers(<<"-", rest::binary>>, width, :default), do: modifiers(rest, width, :none)
  defp modifiers(<<"_", rest::binary>>, width, :default), do: modifiers(rest, width, :space)
  defp modifiers(<<"0", rest::binary>>, -1, :default), do: modifiers(rest, -1, :zero)

  defp modifiers(<<byte, rest::binary>>, width, pad)
       when :erlang.andalso(byte >= ?0, byte <= ?9) do
    next = width_number(width) * 10 + byte - ?0

    case next > 1024 do
      true -> {-2, 0, :default, rest}
      false -> modifiers(rest, next, pad)
    end
  end

  defp modifiers(<<code, rest::binary>> = format, width, pad) do
    case :erlang.is_map_key(code, %{?a => true, ?A => true, ?b => true, ?B => true, ?c => true, ?d => true,
      ?f => true, ?H => true, ?I => true, ?j => true, ?m => true, ?M => true, ?p => true, ?P => true,
      ?q => true, ?S => true, ?s => true, ?u => true, ?x => true, ?X => true, ?y => true, ?Y => true,
      ?z => true, ?Z => true, ?% => true}) do
      true -> {code, effective_width(width, code), effective_pad(pad, code), rest}
      false -> {-1, 0, :default, format}
    end
  end

  defp modifiers("", _width, _padding), do: {-1, 0, :default, ""}

  defp invalid_directive(format) do
    directive = case String.next_grapheme(format) do
      {first, _} -> first
      nil -> ""
    end

    <<"invalid strftime format: %", directive::binary>>
  end

  defp width_number(-1), do: 0
  defp width_number(width), do: width
  defp effective_width(width, _) when width >= 0, do: width

  defp effective_width(-1, code)
       when :erlang.is_map_key(code, %{?d => true, ?H => true, ?I => true, ?m => true, ?M => true,
         ?S => true, ?y => true}), do: 2

  defp effective_width(-1, ?j), do: 3
  defp effective_width(-1, ?Y), do: 4
  defp effective_width(-1, ?z), do: 4
  defp effective_width(-1, _), do: 0

  defp effective_pad(:default, code)
       when :erlang.is_map_key(code, %{?a => true, ?A => true, ?b => true, ?B => true, ?p => true,
         ?P => true, ?Z => true}), do: :space

  defp effective_pad(:default, _), do: :zero
  defp effective_pad(pad, _), do: pad

  @spec render(integer(), map(), map(), non_neg_integer(), integer(), atom()) :: binary()
  defp render(?c, value, options, active, width, pad),
    do: preferred(value, options, active, width, pad, 1, :preferred_datetime, :preferred_datetime_invoked,
      "%Y-%m-%d %H:%M:%S")

  defp render(?x, value, options, active, width, pad),
    do: preferred(value, options, active, width, pad, 2, :preferred_date, :preferred_date_invoked, "%Y-%m-%d")

  defp render(?X, value, options, active, width, pad),
    do: preferred(value, options, active, width, pad, 4, :preferred_time, :preferred_time_invoked, "%H:%M:%S")

  defp render(?f, %{microsecond: {ticks, precision}}, _options, _active, _width, _pad) do
    digits = pad_left(:erlang.integer_to_binary(ticks), 6, :zero)
    binary_part(digits, 0, max(precision, 1))
  end

  defp render(?s, value, _options, _active, _width, _pad), do: :erlang.integer_to_binary(epoch_seconds(value))

  defp render(?Y, %{year: year}, _options, _active, width, pad) do
    sign = if_negative(year, "-", "")
    <<sign::binary, pad_left(:erlang.integer_to_binary(abs(year)), width, pad)::binary>>
  end

  defp render(?z, %{utc_offset: utc, std_offset: std}, _options, _active, width, pad) do
    offset = utc + std
    minutes = div(abs(offset), 60)
    digits = :erlang.integer_to_binary(div(minutes, 60) * 100 + rem(minutes, 60))
    <<if_negative(offset, "-", "+")::binary, pad_left(digits, width, pad)::binary>>
  end

  defp render(?z, _value, _options, _active, _width, _pad), do: ""

  defp render(code, value, options, _active, width, pad), do: pad_left(field(code, value, options), width, pad)

  defp field(?%, _value, _options), do: "%"
  defp field(?Z, %{zone_abbr: abbreviation}, _options), do: abbreviation
  defp field(?Z, _value, _options), do: ""
  defp field(?d, %{day: day}, _options), do: :erlang.integer_to_binary(day)
  defp field(?H, %{hour: hour}, _options), do: :erlang.integer_to_binary(hour)
  defp field(?I, %{hour: hour}, _options), do: :erlang.integer_to_binary(rem(hour + 23, 12) + 1)
  defp field(?m, %{month: month}, _options), do: :erlang.integer_to_binary(month)
  defp field(?M, %{minute: minute}, _options), do: :erlang.integer_to_binary(minute)
  defp field(?S, %{second: second}, _options), do: :erlang.integer_to_binary(second)
  defp field(?y, %{year: year}, _options), do: :erlang.integer_to_binary(rem(year, 100))
  defp field(?b, %{month: month} = value, options), do: Options.name(options, :abbreviated_month_names, month, value)
  defp field(?B, %{month: month} = value, options), do: Options.name(options, :month_names, month, value)
  defp field(?p, %{hour: hour} = value, options), do: case_period(:upcase, period(hour, value, options))
  defp field(?P, %{hour: hour} = value, options), do: case_period(:downcase, period(hour, value, options))

  defp field(code, %{calendar: calendar, year: year, month: month, day: day} = value, options)
       when :erlang.andalso(is_atom(calendar), :erlang.is_map_key(code,
              %{?a => true, ?A => true, ?j => true, ?q => true, ?u => true})) do
    date = %{calendar: calendar, year: year, month: month, day: day}
    date_field(code, date, value, options)
  end

  defp field(code, %{calendar: calendar, year: _, month: _, day: _}, _options)
       when :erlang.is_map_key(code, %{?a => true, ?A => true, ?j => true, ?q => true, ?u => true}) do
    callback = case code do
      ?j -> "day_of_year"
      ?q -> "quarter_of_year"
      _ -> "day_of_week"
    end
    invalid_calendar_call(calendar, callback)
  end

  defp field(code, value, _options) do
    case required_key(code) do
      nil -> :erlang.error(:function_clause)
      key -> :erlang.error(%KeyError{key: key, term: value})
    end
  end

  defp date_field(?a, date, value, options),
    do: Options.name(options, :abbreviated_day_of_week_names, Date.day_of_week(date), value)

  defp date_field(?A, date, value, options),
    do: Options.name(options, :day_of_week_names, Date.day_of_week(date), value)

  defp date_field(?j, date, _value, _options), do: :erlang.integer_to_binary(Date.day_of_year(date))
  defp date_field(?q, date, _value, _options), do: :erlang.integer_to_binary(Date.quarter_of_year(date))
  defp date_field(?u, date, _value, _options), do: :erlang.integer_to_binary(Date.day_of_week(date))

  defp required_key(?d), do: :day
  defp required_key(?f), do: :microsecond
  defp required_key(?H), do: :hour
  defp required_key(?I), do: :hour
  defp required_key(?m), do: :month
  defp required_key(?b), do: :month
  defp required_key(?B), do: :month
  defp required_key(?M), do: :minute
  defp required_key(?S), do: :second
  defp required_key(?p), do: :hour
  defp required_key(?P), do: :hour
  defp required_key(?Y), do: :year
  defp required_key(?y), do: :year
  defp required_key(_), do: nil

  defp period(hour, value, options) do
    label = case hour < 12 do
      true -> :am
      false -> :pm
    end
    Options.name(options, :am_pm_names, label, value)
  end

  defp case_period(:upcase, value) when is_binary(value), do: String.upcase(value)
  defp case_period(:downcase, value) when is_binary(value), do: String.downcase(value)

  defp case_period(function, _value),
    do: :erlang.error(%FunctionClauseError{module: String, function: function, arity: 2})

  defp epoch_seconds(%{calendar: calendar, year: _, month: _, day: _, hour: _, minute: _, second: _,
                       microsecond: _, utc_offset: _, std_offset: _} = value)
       when is_atom(calendar),
       do: NaiveDateTime.diff(DateTime.shift_zone!(value, "Etc/UTC"), unix_epoch())

  defp epoch_seconds(%{calendar: calendar, year: _, month: _, day: _, hour: _, minute: _, second: _,
                       microsecond: _, utc_offset: _, std_offset: _}) do
    name = Kernel.inspect(calendar)
    message = <<"you attempted to apply a function on ", name::binary,
      ". Modules (the first argument of apply) must always be an atom">>
    :erlang.error(ArgumentError.exception(message))
  end

  defp epoch_seconds(%{calendar: calendar, year: _, month: _, day: _, hour: _, minute: _, second: _,
                       microsecond: _} = value)
       when is_atom(calendar),
       do: NaiveDateTime.diff(value, unix_epoch())

  defp epoch_seconds(%{calendar: calendar, year: _, month: _, day: _, hour: _, minute: _, second: _,
                       microsecond: _}),
       do: invalid_calendar_call(calendar, "day_rollover_relative_to_midnight_utc")

  defp epoch_seconds(_value), do: :erlang.error(:function_clause)

  defp invalid_calendar_call(calendar, callback) do
    name = Kernel.inspect(calendar)
    message = <<"you attempted to apply a function named :", callback::binary, " on ",
      name::binary, ". If you are using Kernel.apply/3, make sure the module is an atom. ",
      "If you are using the dot syntax, such as module.function(), make sure the left-hand side ",
      "of the dot is an atom representing a module">>
    :erlang.error(ArgumentError.exception(message))
  end

  defp unix_epoch(), do: %NaiveDateTime{year: 1970, month: 1, day: 1, hour: 0, minute: 0, second: 0}

  @spec preferred(map(), map(), non_neg_integer(), integer(), atom(), non_neg_integer(), atom(), atom(), binary()) :: binary()
  defp preferred(value, options, active, width, pad, bit, name, flag, default) do
    case :erlang.orelse(:erlang.band(active, bit) != 0, Map.get(options, flag, false) === true) do
      true ->
        text = :erlang.atom_to_binary(name)
        :erlang.error(ArgumentError.exception(<<"tried to format ", text::binary,
          " within another ", text::binary, " format">>))

      false ->
        case Map.get(options, name, default) do
          format when is_binary(format) ->
            {reversed, count} = scan(format, value, options, :erlang.bor(active, bit), [], 0)
            padding = padding(pad, max(0, width - count))
            :erlang.iolist_to_binary([padding | :lists.reverse(reversed)])

          _ ->
            :erlang.error(%FunctionClauseError{module: Calendar, function: :parse, arity: 4})
        end
    end
  end

  defp if_negative(value, negative, _positive) when value < 0, do: negative
  defp if_negative(_value, _negative, positive), do: positive

  defp pad_left(binary, width, pad) do
    count = max(0, width - byte_size(binary))
    <<padding(pad, count)::binary, binary::binary>>
  end

  defp padding(:none, _count), do: ""
  defp padding(:zero, count), do: :binary.copy("0", count)
  defp padding(:space, count), do: :binary.copy(" ", count)
end
