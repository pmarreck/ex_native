Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Version do
  @moduledoc false
  import Kernel, except: [and: 2, or: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2, or: 2]

  def __struct__, do: %Version{major: nil, minor: nil, patch: nil}

  def parse(source) when is_binary(source) do
    case version_parts(source, false) do
      {:ok, {major, minor, patch, pre, build}} when is_integer(patch) ->
        {:ok, %Version{major: major, minor: minor, patch: patch, pre: pre, build: build}}
      _ -> :error
    end
  end

  def parse!(source) when is_binary(source) do
    case parse(source) do
      {:ok, version} -> version
      :error -> :erlang.error(%Version.InvalidVersionError{version: source})
    end
  end

  defp version_parts(source, short) do
    {body, build} = cut(source, ?+)
    {core, pre} = cut(body, ?-)
    {major, rest} = cut(core, ?.)
    {minor, patch} = cut(rest, ?.)

    with {:ok, a} <- decimal(major),
         {:ok, b} <- decimal(minor),
         {:ok, c} <- patch_part(patch, short),
         {:ok, ids} <- prerelease(pre),
         true <- valid_build?(build) do
      {:ok, {a, b, c, ids, build}}
    else
      _ -> :error
    end
  end

  defp cut(nil, _), do: {nil, nil}
  defp cut(source, delimiter) do
    case locate(source, delimiter, 0) do
      -1 -> {source, nil}
      size ->
        <<prefix::binary-size(^size), _, suffix::binary>> = source
        {prefix, suffix}
    end
  end

  defp locate(<<>>, _, _), do: -1
  defp locate(<<byte, _::binary>>, byte, index), do: index
  defp locate(<<_, tail::binary>>, byte, index), do: locate(tail, byte, index + 1)

  defp patch_part(nil, true), do: {:ok, nil}
  defp patch_part(input, _), do: decimal(input)

  defp decimal(<<"0">>), do: {:ok, 0}
  defp decimal(<<first, _::binary>> = input) when first >= ?1 and first <= ?9 and byte_size(input) <= 14,
    do: decimal_digits(input, 0)
  defp decimal(_), do: :error

  defp decimal_digits(<<>>, acc), do: {:ok, acc}
  defp decimal_digits(<<byte, rest::binary>>, acc) when byte >= ?0 and byte <= ?9,
    do: decimal_digits(rest, acc * 10 + byte - ?0)
  defp decimal_digits(_, _), do: :error

  defp prerelease(nil), do: {:ok, []}
  defp prerelease(binary), do: identifiers(binary, [])

  defp identifiers(binary, acc) do
    {head, tail} = cut(binary, ?.)
    case identifier(head) do
      {:ok, id} when is_integer(id) or is_binary(id) ->
        case tail do
          nil -> {:ok, reverse([id | acc], [])}
          rest -> identifiers(rest, [id | acc])
        end
      _ -> :error
    end
  end

  defp identifier(<<>>), do: :error
  defp identifier(binary) do
    case classify(binary, :numeric) do
      :numeric -> decimal(binary)
      :text -> {:ok, binary}
      :error -> :error
    end
  end

  defp valid_build?(nil), do: true
  defp valid_build?(binary), do: build_components?(binary)
  defp build_components?(binary) do
    case cut(binary, ?.) do
      {<<>>, _} -> false
      {head, nil} -> classify(head, :text) != :error
      {head, rest} -> classify(head, :text) != :error and build_components?(rest)
    end
  end

  defp classify(<<>>, kind), do: kind
  defp classify(<<byte, rest::binary>>, kind) when byte >= ?0 and byte <= ?9, do: classify(rest, kind)
  defp classify(<<?-, rest::binary>>, _), do: classify(rest, :text)
  defp classify(<<byte, rest::binary>>, _) when byte >= ?A and byte <= ?Z, do: classify(rest, :text)
  defp classify(<<byte, rest::binary>>, _) when byte >= ?a and byte <= ?z, do: classify(rest, :text)
  defp classify(_, _), do: :error

  defp reverse([], acc), do: acc
  defp reverse([first | rest], acc), do: reverse(rest, [first | acc])

  def compare(left, right), do: compare_parts(parts(left), parts(right))
  defp parts(binary) when is_binary(binary), do: parts(parse!(binary))
  defp parts(%Version{major: a, minor: b, patch: c, pre: pre, build: build}), do: {a, b, c, pre, build}

  defp compare_parts({a1, b1, c1, pre1, _}, {a2, b2, c2, pre2, _}) do
    case order({a1, b1, c1}, {a2, b2, c2}) do
      :eq -> compare_pre(pre1, pre2)
      other -> other
    end
  end

  defp order(left, right) when left < right, do: :lt
  defp order(left, right) when left > right, do: :gt
  defp order(_, _), do: :eq
  defp compare_pre([], [_ | _]), do: :gt
  defp compare_pre([_ | _], []), do: :lt
  defp compare_pre(left, right), do: compare_identifiers(left, right)
  defp compare_identifiers([], []), do: :eq
  defp compare_identifiers([], [_ | _]), do: :lt
  defp compare_identifiers([_ | _], []), do: :gt
  defp compare_identifiers([left | left_tail], [right | right_tail]) do
    case order(left, right) do
      :eq -> compare_identifiers(left_tail, right_tail)
      other -> other
    end
  end

  def to_string(%Version{major: major, minor: minor, patch: patch, pre: pre, build: build}) do
    first = Integer.to_string(major)
    second = Integer.to_string(minor)
    third = Integer.to_string(patch)
    output = <<first::binary, ?., second::binary, ?., third::binary>>
    output = case pre do
      [] -> output
      [id | rest] -> format_pre(rest, <<output::binary, ?-, identifier_text(id)::binary>>)
    end
    case build do
      nil -> output
      binary -> <<output::binary, ?+, binary::binary>>
    end
  end

  defp format_pre([], output), do: output
  defp format_pre([id | rest], output),
    do: format_pre(rest, <<output::binary, ?., identifier_text(id)::binary>>)

  defp identifier_text(id) when is_integer(id), do: Integer.to_string(id)
  defp identifier_text(id), do: id

  def parse_requirement(source) when is_binary(source) do
    case tokenize_requirement(trim_spaces(source), []) do
      {:ok, lexed} -> {:ok, %Version.Requirement{source: source, lexed: lexed}}
      :error -> :error
    end
  end

  def parse_requirement!(source) when is_binary(source) do
    case parse_requirement(source) do
      {:ok, requirement} -> requirement
      :error -> :erlang.error(%Version.InvalidRequirementError{requirement: source})
    end
  end

  def compile_requirement(%Version.Requirement{} = requirement), do: requirement

  defp trim_spaces(<<?\s, rest::binary>>), do: trim_spaces(rest)
  defp trim_spaces(rest), do: rest

  defp operator(<<">=", rest::binary>>), do: {:>=, rest}
  defp operator(<<"<=", rest::binary>>), do: {:<=, rest}
  defp operator(<<"==", rest::binary>>), do: {:==, rest}
  defp operator(<<"!=", rest::binary>>), do: not_equal("!=", rest)
  defp operator(<<"~>", rest::binary>>), do: {:~>, rest}
  defp operator(<<?>, rest::binary>>), do: {:>, rest}
  defp operator(<<?<, rest::binary>>), do: {:<, rest}
  defp operator(<<?!, rest::binary>>), do: not_equal("!", rest)
  defp operator(rest), do: {:==, rest}

  defp not_equal(operator, rest) do
    IO.puts(:stderr, <<"warning: ", operator::binary,
      " inside Version requirements is deprecated, use ~> or >= instead">>)
    {:!=, rest}
  end

  defp tokenize_requirement(input, acc) do
    {operator, rest} = operator(input)
    {version, remaining} = cut(trim_spaces(rest), ?\s)
    case version_parts(version, operator == :~>) do
      {:ok, {major, minor, patch, pre, build}} ->
        target = {major, minor, patch, pre, build_identifiers(build)}
        requirement_tail(trim_spaces(remaining), [target, operator | acc])
      :error -> :error
    end
  end

  defp build_identifiers(nil), do: []
  defp build_identifiers(build) when is_binary(build), do: String.split(build, ".")

  defp requirement_tail(nil, acc), do: {:ok, reverse(acc, [])}
  defp requirement_tail(<<>>, acc), do: {:ok, reverse(acc, [])}
  defp requirement_tail(<<"and ", rest::binary>>, acc), do: tokenize_requirement(trim_spaces(rest), [:and | acc])
  defp requirement_tail(<<"or ", rest::binary>>, acc), do: tokenize_requirement(trim_spaces(rest), [:or | acc])
  defp requirement_tail(_, _), do: :error

  def match?(version, requirement), do: match?(version, requirement, [])
  def match?(version, requirement, options) when is_binary(requirement),
    do: match?(version, parse_requirement!(requirement), options)
  def match?(version, %Version.Requirement{lexed: [operator, target | suffix]}, options) do
    candidate = parts(version)
    pre = allow_pre(options)
    match_tail(suffix, candidate, pre, match_one(operator, candidate, target, pre))
  end

  defp allow_pre([]), do: true
  defp allow_pre([{:allow_pre, value} | _]), do: value
  defp allow_pre([_ | rest]), do: allow_pre(rest)

  defp match_tail([], _, _, result), do: result
  defp match_tail([:and, operator, target | suffix], candidate, pre, result) do
    match_tail(suffix, candidate, pre, result and match_one(operator, candidate, target, pre))
  end
  defp match_tail([:or, operator, target | suffix], candidate, pre, result) do
    result or match_tail(suffix, candidate, pre, match_one(operator, candidate, target, pre))
  end

  defp match_one(:~>, version, {major, minor, nil, pre, build}, allow_pre),
    do: pessimistic?(version, {major, minor, 0, pre, build}, {major + 1, 0, 0, [0], nil}, allow_pre)
  defp match_one(:~>, version, {major, minor, _, _, _} = target, allow_pre),
    do: pessimistic?(version, target, {major, minor + 1, 0, [0], nil}, allow_pre)
  defp match_one(operator, version, target, allow_pre) do
    result = compare_parts(version, target)
    case operator do
      :== -> result == :eq
      :!= -> result != :eq
      :< -> result == :lt
      :<= -> result != :gt
      :> -> result == :gt and permitted_pre?(version, target, allow_pre)
      :>= -> result != :lt and permitted_pre?(version, target, allow_pre)
    end
  end

  defp pessimistic?(version, lower, upper, allow_pre),
    do: compare_parts(version, lower) != :lt and compare_parts(version, upper) == :lt and permitted_pre?(version, lower, allow_pre)

  defp permitted_pre?({_, _, _, pre, _}, {_, _, _, expected_pre, _}, allow_pre),
    do: allow_pre or expected_pre != [] or pre == []
end
