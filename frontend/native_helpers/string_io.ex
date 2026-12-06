Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.StringIO do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false

  alias ExNative.Native.StringDevice

  def open(input), do: open(input, [])

  def open(input, callback) when is_binary(input) and is_function(callback, 1),
    do: open(input, [], callback)

  def open(input, options) when is_binary(input) and is_list(options),
    do: GenServer.start(StringDevice, {self(), input, options})

  def open(input, options, callback)
      when is_binary(input) and is_list(options) and is_function(callback, 1) do
    {:ok, device} = open(input, options)

    try do
      {:ok, callback.(device)}
    after
      {:ok, _buffers} = close(device)
    end
  end

  def contents(device) when is_pid(device), do: GenServer.call(device, :contents)
  def flush(device) when is_pid(device), do: GenServer.call(device, :flush)
  def close(device) when is_pid(device), do: GenServer.call(device, :close)
end

defmodule ExNative.Native.StringDevice do
  @moduledoc false

  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @compile {:no_warn_undefined, {:exnative_bif, :io_scan_callback, 3}}
  @compile {:no_warn_undefined, {:exnative_bif, :io_scan_dispatch, 4}}

  def init({owner, input, options}) do
    Process.monitor(owner)
    encoding = option(options, :encoding, :unicode)
    capture = option(options, :capture_prompt, false)
    {:ok, {input, <<>>, encoding, capture}}
  end

  defp option([], _key, default), do: default
  defp option([{key, nil} | _], key, default), do: default
  defp option([{key, false} | _], key, default), do: default
  defp option([{key, value} | _], key, _default), do: value
  defp option([_ | rest], key, default), do: option(rest, key, default)

  def handle_call(:contents, _caller, {input, output, _, _} = buffers),
    do: {:reply, {input, output}, buffers}

  def handle_call(:flush, _caller, {input, output, encoding, capture}),
    do: {:reply, output, {input, <<>>, encoding, capture}}

  def handle_call(:close, _caller, {input, output, _, _} = buffers),
    do: {:stop, :normal, {:ok, {input, output}}, buffers}

  def handle_info({:io_request, from, tag, request}, buffers) when is_pid(from) do
    {reply, next} = dispatch(request, buffers)
    send(from, {:io_reply, tag, reply})
    {:noreply, next}
  end

  def handle_info({:file_request, from, tag, _request}, buffers) when is_pid(from) do
    send(from, {:file_reply, tag, {:error, :enotsup}})
    {:noreply, buffers}
  end

  def handle_info({:DOWN, _, _, _, _}, buffers), do: {:stop, :shutdown, buffers}
  def handle_info(_message, buffers), do: {:noreply, buffers}

  defp dispatch(:getopts, {_, _, encoding, _} = buffers),
    do: {[binary: true, encoding: encoding], buffers}

  defp dispatch({:setopts, [encoding: :unicode]}, {input, output, _, capture}),
    do: {:ok, {input, output, :unicode, capture}}

  defp dispatch({:setopts, [encoding: :latin1]}, {input, output, _, capture}),
    do: {:ok, {input, output, :latin1, capture}}

  defp dispatch({:setopts, _}, buffers), do: {{:error, :enotsup}, buffers}
  defp dispatch({:get_geometry, :columns}, buffers), do: {{:error, :enotsup}, buffers}
  defp dispatch({:get_geometry, :rows}, buffers), do: {{:error, :enotsup}, buffers}

  defp dispatch({:put_chars, chars} = request, buffers),
    do: write(chars, :latin1, request, buffers)

  defp dispatch({:put_chars, encoding, chars} = request, buffers),
    do: write(chars, encoding, request, buffers)

  defp dispatch({:get_chars, prompt, count}, buffers) when is_integer(count) and count >= 0,
    do: read_chars(:latin1, prompt, count, buffers)

  defp dispatch({:get_chars, encoding, prompt, count}, buffers) when is_integer(count) and count >= 0,
    do: read_chars(encoding, prompt, count, buffers)

  defp dispatch({:get_line, prompt}, buffers), do: read_line(:latin1, prompt, buffers)
  defp dispatch({:get_line, encoding, prompt}, buffers), do: read_line(encoding, prompt, buffers)
  defp dispatch({:get_password, encoding}, buffers), do: read_line(encoding, <<>>, buffers)

  defp dispatch({:get_until, prompt, _, _, _} = request, buffers),
    do: :exnative_bif.io_scan_dispatch(:latin1, prompt, request, buffers)

  defp dispatch({:get_until, encoding, prompt, _, _, _} = request, buffers),
    do: :exnative_bif.io_scan_dispatch(encoding, prompt, request, buffers)

  defp dispatch({:requests, requests}, buffers), do: batch(requests, {:ok, buffers})
  defp dispatch(_request, buffers), do: {{:error, :request}, buffers}

  defp batch([request | rest], {:ok, buffers}), do: batch(rest, dispatch(request, buffers))
  defp batch(_remaining, completed), do: completed

  defp write(chars, from, request, {input, output, encoding, capture} = buffers) do
    case :unicode.characters_to_binary(chars, from, encoding) do
      bytes when is_binary(bytes) -> {:ok, {input, <<output::binary, bytes::binary>>, encoding, capture}}
      _ -> {{:error, {:no_translation, from, encoding}}, buffers}
    end
  rescue
    ArgumentError -> {{:error, request}, buffers}
  end

  defp read_chars(encoding, prompt, count, {input, _, _, _} = buffers) do
    case input do
      <<>> ->
        {:eof, after_read(buffers, <<>>, prompt)}

      _ ->
        case prefix_length(input, encoding, count) do
          :invalid -> {{:error, :invalid_unicode}, buffers}
          length -> read_prefix(input, length, prompt, buffers, false)
        end
    end
  end

  defp prefix_length(input, :latin1, count), do: min(byte_size(input), count)
  defp prefix_length(input, :unicode, count), do: utf8_prefix(input, count, byte_size(input))

  defp utf8_prefix(rest, 0, original), do: original - byte_size(rest)
  defp utf8_prefix(<<>>, _count, original), do: original
  defp utf8_prefix(<<_::utf8, rest::binary>>, count, original), do: utf8_prefix(rest, count - 1, original)
  defp utf8_prefix(_invalid, _count, _original), do: :invalid

  def scan_device(encoding, prompt, request, {input, _, _, _} = buffers) do
    case scan(input, encoding, request, [], 0) do
      :error ->
        {:error, buffers}

      {:scanned, result, remaining, read_count} ->
        {scan_result(result, encoding), scan_buffers(buffers, remaining, prompt, read_count)}
    end
  end

  defp scan(<<>>, encoding, request, continuation, read_count),
    do: scan_eof(encoding, request, continuation, read_count)

  defp scan(input, encoding, request, continuation, read_count) do
    length =
      case :binary.match(input, "\n") do
        :nomatch -> byte_size(input)
        {index, 1} -> index + 1
      end

    case valid_line?(input, length, encoding) do
      false ->
        :error

      true ->
        <<chunk::binary-size(^length), rest::binary>> = input
        chars = scan_charlist(chunk, encoding)

        case :exnative_bif.io_scan_callback(request, continuation, chars) do
          {:done, result, :eof} ->
            {:scanned, result, rest, read_count + 1}

          {:done, result, extra} ->
            remaining = scan_remainder(extra, scan_charlist(rest, encoding))
            {:scanned, result, scan_binary(remaining, encoding), read_count + 1}

          {:more, next} ->
            scan(rest, encoding, request, next, read_count + 1)
        end
    end
  end

  defp scan_eof(encoding, request, continuation, read_count) do
    case :exnative_bif.io_scan_callback(request, continuation, :eof) do
      {:done, result, :eof} ->
        {:scanned, result, <<>>, read_count + 1}

      {:done, result, extra} ->
        {:scanned, result, scan_binary(extra, encoding), read_count + 1}

      {:more, next} ->
        scan_eof(encoding, request, next, read_count + 1)
    end
  end

  defp scan_remainder(extra, rest) when is_list(extra), do: :erlang.++(extra, rest)
  defp scan_remainder(_invalid, _rest), do: :erlang.error(:badarg)

  defp scan_charlist(bytes, :unicode), do: String.to_charlist(bytes)
  defp scan_charlist(bytes, :latin1), do: :erlang.binary_to_list(bytes)

  defp scan_result(value, encoding) when is_list(value), do: scan_binary(value, encoding)
  defp scan_result(value, _encoding), do: value

  defp scan_binary(bytes, _encoding) when is_binary(bytes), do: bytes
  defp scan_binary(chars, :unicode) when is_list(chars), do: List.to_string(chars)
  defp scan_binary(chars, :latin1) when is_list(chars), do: :erlang.list_to_binary(chars)

  defp scan_buffers({_, output, encoding, false}, remaining, _prompt, _read_count),
    do: {remaining, output, encoding, false}

  defp scan_buffers({_, output, encoding, true}, remaining, prompt, read_count) do
    bytes = :binary.copy(IO.chardata_to_string(prompt), read_count)
    {remaining, <<output::binary, bytes::binary>>, encoding, true}
  end

  defp read_line(_encoding, prompt, {<<>>, _, _, _} = buffers),
    do: {:eof, after_read(buffers, <<>>, prompt)}

  defp read_line(encoding, prompt, {input, _, _, _} = buffers) do
    {length, newline} =
      case :binary.match(input, "\n") do
        :nomatch -> {byte_size(input), false}
        {index, 1} -> {index + 1, true}
      end

    case valid_line?(input, length, encoding) do
      true -> read_prefix(input, length, prompt, buffers, newline)
      false -> {{:error, :collect_line}, buffers}
    end
  end

  defp valid_line?(_input, _length, :latin1), do: true
  defp valid_line?(input, length, :unicode), do: String.valid?(:erlang.binary_part(input, 0, length))

  defp read_prefix(input, length, prompt, buffers, newline) do
    <<part::binary-size(^length), rest::binary>> = input
    {line_ending(part, newline), after_read(buffers, rest, prompt)}
  end

  defp line_ending(part, true) when byte_size(part) >= 2 do
    prefix_length = byte_size(part) - 2

    case part do
      <<prefix::binary-size(^prefix_length), "\r\n">> -> <<prefix::binary, "\n">>
      _ -> part
    end
  end

  defp line_ending(part, _newline), do: part

  defp after_read({_, output, encoding, false}, input, _prompt),
    do: {input, output, encoding, false}

  defp after_read({_, output, encoding, true}, input, prompt) do
    <<bytes::binary>> = IO.chardata_to_string(prompt)
    {input, <<output::binary, bytes::binary>>, encoding, true}
  end
end
