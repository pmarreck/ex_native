defmodule StdlibCalls.Version do
  def calls do
    versions = for core <- ["0.0.0", "1.2.3", "2.3.0", "99999999999999.2.3", "01.2.3", "1.2"],
      pre <- ["", "-rc.2", "-1", "-01", "-abc.0", "-é"], build <- ["", "+001", "+abc.23", "+"],
      do: core <> pre <> build
    valid = Enum.flat_map(versions, fn version ->
      case Version.parse(version) do
        {:ok, parsed} -> [parsed]
        :error -> []
      end
    end)
    requirements = [">= 0.0.0", "~> 1.2", "~> 2.3.0-rc.2", "1.2.3+abc.23",
      "> 1.0.0 and < 2.0.0 or == 2.3.0", ">= 01.2.3", "~> 2", "1.2.3 or"]
    parsing = for version <- versions, name <- [:parse, :parse!], do: {name, [version]}
    formatting = for version <- valid, do: {:to_string, [version]}
    comparing = for version <- valid, other <- Enum.take(valid, 10), do: {:compare, [version, other]}
    matching = for version <- valid, text <- requirements, opts <- [[], [allow_pre: false]],
      do: {:match?, [version, text, opts]}
    parsing_requirements = for requirement <- requirements, name <- [:parse_requirement, :parse_requirement!],
      do: {name, [requirement]}
    compiled = for requirement <- requirements, {:ok, value} <- [Version.parse_requirement(requirement)],
      do: {:compile_requirement, [value]}
    [{:__struct__, []} | parsing ++ formatting ++ comparing ++ matching ++ parsing_requirements ++ compiled]
  end
end
