defmodule NativeUpstreamAssertions do
  # A match passes when it matches and binds its variables, whatever
  # the value, as ExUnit's assert/1 treats one.
  defmacro assert({:=, _, [_pattern, _value]} = match), do: match

  defmacro assert(value) do
    quote do
      if unquote(value), do: :ok, else: raise("pinned assertion failed")
    end
  end

  defmacro refute(value) do
    quote do
      assert(!unquote(value))
    end
  end

  defmacro flunk(message) do
    quote do
      raise(unquote(message))
    end
  end

  # Returns the exception, as ExUnit's assert_raise/2 does.
  defmacro assert_raise(type, assertion) do
    quote do
      result =
        try do
          unquote(assertion).()
          nil
        rescue
          error in [unquote(type)] -> error
        end

      assert(result != nil)
      result
    end
  end

  # A doctest's expected message that ends in ... matches any
  # message with that prefix, as ExUnit.DocTest compares them.
  defmacro assert_doctest_raise(type, message, assertion) do
    match_message =
      if String.ends_with?(message, "...") do
        prefix = binary_part(message, 0, byte_size(message) - 3)

        quote do
          actual = Exception.message(error)

          byte_size(actual) >= unquote(byte_size(prefix)) and
            binary_part(actual, 0, unquote(byte_size(prefix))) == unquote(prefix)
        end
      else
        quote(do: Exception.message(error) == unquote(message))
      end

    quote do
      result =
        try do
          unquote(assertion).()
          false
        rescue
          error in [unquote(type)] -> unquote(match_message)
        end

      assert(result)
    end
  end

  defmacro assert_raise(type, message, assertion) do
    quote do
      expected_message = unquote(message)

      result =
        try do
          unquote(assertion).()
          false
        rescue
          error in [unquote(type)] ->
            actual_message = Exception.message(error)

            case is_binary(expected_message) do
              true -> actual_message == expected_message
              false -> actual_message =~ expected_message
            end
        end

      assert(result)
    end
  end
end
