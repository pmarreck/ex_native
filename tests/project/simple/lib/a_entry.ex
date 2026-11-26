defmodule ProjectEntrypoint do
  require ProjectDependency
  @seed Application.compile_env(:native_project, :seed)
  def main do
    value = ProjectDependency.twice(ProjectDependency.offset(@seed))
    IO.puts(:project_atom_helper.adjust(ProjectModel.new(value).value))
  end
end
