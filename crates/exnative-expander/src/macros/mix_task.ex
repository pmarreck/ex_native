defmodule Mix.Task do
  defmacro __using__(opts) do
    quote bind_quoted: [opts: opts] do
      @behaviour Mix.Task
      if Keyword.has_key?(opts, :shortdoc) do
        @shortdoc Keyword.fetch!(opts, :shortdoc)
      end

      if Keyword.has_key?(opts, :requirements) do
        @requirements Keyword.fetch!(opts, :requirements)
      end
    end
  end
end

defmodule Mix.Task.Compiler do
  defmacro __using__(_opts) do
    quote do
      @behaviour Mix.Task.Compiler
      use Mix.Task
    end
  end
end

defmodule Mix.Generator do
  defmacro embed_template(name, contents) do
    quote bind_quoted: [name: name, contents: contents] do
      require EEx
      EEx.function_from_string(:defp, :"#{name}_template", "<% _ = assigns %>" <> contents, [:assigns])
    end
  end

  defmacro embed_text(name, contents) do
    quote bind_quoted: [name: name, contents: contents] do
      defp unquote(:"#{name}_text")(), do: unquote(contents)
    end
  end
end
