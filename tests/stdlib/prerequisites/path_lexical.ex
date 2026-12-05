defmodule NativePathLexicalContract do
  def main do
    expansions()
    relative_paths()
    relative_options()
    IO.puts("complete")
  end

  def home do
    IO.inspect({:only_home, capture_expansion(fn -> Path.expand("~") end)})
    IO.inspect({:home_component, capture_expansion(fn -> Path.expand("~/a/../leaf") end)})
    IO.inspect({:absolute_with_home_base, capture_expansion(fn -> Path.expand("/absolute", "~") end)})
    IO.inspect({:tilde_name, Path.expand("~other")})
    IO.puts("complete")
  end

  defp expansions do
    paths = [
      "", ".", "..", "../..", "./dir/../item", "~/project/../leaf", "~", "~other",
      "~other/child", "~\\project", "x/~", "/../root/./leaf", "/root///a/../../",
      "//server/share/../leaf", "C:\\base\\..\\leaf", "c:one/../leaf", <<255, 47, 46, 46, 47, 254>>
    ]

    for path <- paths do
      IO.inspect({:expand, path, capture_expansion(fn -> Path.expand(path) end)})
    end

    for path <- paths,
        base <- ["", ".", "base/child", "../../base", "/foo/../bar", "~", "~/work", "~other"] do
      IO.inspect({:expand_base, path, base, capture_expansion(fn -> Path.expand(path, base) end)})
    end

    IO.inspect({:expand_chardata, Path.expand([["~", [47]], [233], "/../leaf"])})
    IO.inspect({:expand_chardata_base, Path.expand(["leaf", [?x]], ["base/", [233]])})
  end

  defp relative_paths do
    paths = [
      "", "/", ".", "..", "../../leaf", "../base/./leaf", "a", "a/../b", "a/b/c",
      "/a", "/a/b/c", "/../a/b", "///a//b/", "//server/share/../leaf", "C:/base/leaf",
      "C:base/leaf", "D:/base", "/\\server/share", "café/日本", <<255, 47, 254>>
    ]

    for path <- paths, base <- paths do
      IO.inspect({:relative, path, base, capture(fn -> Path.relative_to(path, base) end)})
      IO.inspect({:force, path, base, capture(fn -> Path.relative_to(path, base, force: true) end)})
    end

    for path <- paths do
      IO.inspect({:cwd, path, Path.relative_to_cwd(path)})
      IO.inspect({:cwd_forced, path, Path.relative_to_cwd(path, force: true)})
    end

    IO.inspect({:relative_chardata, Path.relative_to([["a", [47]], [233]], ["a", [47], "b"])})
    IO.inspect({:cwd_chardata, Path.relative_to_cwd(["a", [47], [233]])})
  end

  defp relative_options do
    for options <- [
      [force: true, force: false],
      [force: false, force: true],
      [force: nil],
      [force: :truthy],
      [other: true],
      [:force],
      [{:force, true, :extra}],
      [{:other, true, :extra}, {:force, true}]
    ] do
      IO.inspect({:option_absolute, options, capture(fn -> Path.relative_to("/a/b", "/q/r", options) end)})
      IO.inspect({:option_relative, options, capture(fn -> Path.relative_to("a/b", "q/r", options) end)})
    end
  end

  defp capture(fun) do
    {:ok, fun.()}
  catch
    :error, reason -> {:error, reason}
  end

  defp capture_expansion(fun) do
    {:ok, fun.()}
  rescue
    error in File.Error -> {:error, {:file_error, error.action, error.path, error.reason}}
    error in RuntimeError -> {:error, {:runtime_error, error.message}}
    FunctionClauseError -> {:error, :function_clause}
  end
end
