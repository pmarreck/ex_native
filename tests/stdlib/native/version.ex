defmodule NativeVersionContract do
  def main do
    initial = Version.__struct__()
    IO.inspect({initial.major, initial.minor, initial.patch, initial.pre, initial.build})
    IO.puts(inspect(initial))
    IO.inspect(Version.parse("invalid") == :error)
    IO.inspect(Version.parse!("1.2.3+release").build)
    IO.inspect(Version.parse_requirement("invalid") == :error)
    styled(Version.parse!("1.2.3-rc.9+sha.007"), Version.parse_requirement!(">= 1.0.0"))
    for text <- ["1.0.0", "1.2.3-rc.9+sha.007", "0.3.2-0", "99999999999999.2.3",
                 "1.0.0+100000000000000", "1.0.0-100000000000000-alpha", "1.2.03", "1.2.3-01",
                 "1.2.3-100000000000000", "1.2.3-", "1.2.3+", "1.2.3-Ã§", "1.2", "", <<"1.2.3+", 0>>] do
      show(text)
    end

    for {left, right} <- [{"1.2.3-dev", "1.2.3"}, {"1.2.3+a", "1.2.3+b"},
                          {"1.2.3-9", "1.2.3-10"}, {"1.2.3-9", "1.2.3-a"},
                          {"1.2.3-a", "1.2.3-a.1"}, {"1.4.1", "1.0.0"}] do
      IO.inspect({Version.compare(left, right), Version.compare(Version.parse!(right), left)})
    end

    for {version, source} <- [{"1.2.3", "1.2.3"}, {"1.2.3+a", "==1.2.3+beef.007"}, {"1.2.3-rc.1", ">= 1.0.0"},
                               {"2.1.6-dev", "~> 2.1.2-dev"}, {"3.0.0-dev", "~> 2.1-dev"},
                               {"2.1.5", ">= 2.0.0 and < 2.1.0 or == 2.1.5"},
                               {"2.1.0-dev", ">= 3.0.0 or < 2.1.0 and != 2.0.0"},
                               {"1.2.3", "!1.2.4"}] do
      requirement = Version.parse_requirement!(source)
      compiled = Version.compile_requirement(requirement)
      IO.inspect({Version.match?(version, requirement, allow_pre: false), Version.match?(version, compiled),
        String.Chars.to_string(requirement), inspect(requirement)})
    end

    for input <- ["", "== == 1.2.3", "~> 1", "< 1.2", "1.2.3 or", ">= 01.2.3"] do
      IO.inspect(Version.parse_requirement(input) == :error)
    end
    invalid_version("a")
    invalid_requirement("== == 1.2.3")
    :ok
  end

  defp styled(version, requirement) do
    IO.puts(inspect(version, limit: 2))
    IO.puts(inspect(version, pretty: true, width: 18))
    IO.puts(inspect([requirement], syntax_colors: [string: :green, list: :blue]))
  end

  defp show(text) do
    case Version.parse(text) do
      :error -> IO.inspect({text, :error})
      {:ok, version} ->
        IO.inspect({text, version.major, version.minor, version.patch, version.pre, version.build,
          Version.to_string(version), String.Chars.to_string(version), inspect(version)})
    end
  end

  defp invalid_version(text) do
    Version.parse!(text)
  rescue
    error in Version.InvalidVersionError -> IO.puts(Exception.message(error))
  end

  defp invalid_requirement(text) do
    Version.parse_requirement!(text)
  rescue
    error in Version.InvalidRequirementError -> IO.puts(Exception.message(error))
  end
end
