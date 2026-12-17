-- The Elixir the checks' shell scripts write, for the parser corpus.
--
-- Usage: luajit script-elixir.lua OUT ROOT SCRIPT...
--
-- A script writes an Elixir file (.ex or .exs) only as a quoted heredoc
-- that cat writes whole:
--
--     cat > NAME.ex <<'ELIXIR'
--     ...
--     ELIXIR
--
-- whose body this writes to OUT/PATH/LINE.EXT, PATH being the script's path
-- under ROOT and LINE the heredoc's first line, so that pinned Elixir's
-- parser and ours can be compared on exactly the text the script writes.
-- Any other write of an Elixir file through a redirection or tee (printf,
-- echo, sed, an unquoted heredoc, an append) fails, naming the line, as
-- its text could not be compared, unless the comment line just before the
-- command says why it need not be, such as that only Elixir's own tools
-- read the file:
--
--     # parser corpus: not compared, REASON
--
-- Generated cases use "# parser corpus: captured NAME". The independent
-- test saves each exact variant in a second output. The comparison
-- checks that the named group contributed source files before parsing.
--
-- Heredoc bodies are not read as commands. It prints how many heredocs it
-- took and how many writes such comments exempt.
local out, root = arg[1], arg[2]
assert(out and root and arg[3], "usage: luajit script-elixir.lua OUT ROOT SCRIPT...")

local errors, written, exempt, captured = {}, 0, 0, 0

local function elixir_target(target)
  local t = target:gsub("[\"']", "")
  return t:match("%.exs?$") and t
end

-- The positions of `<<` and of `>` or `>>` outside quotes and arithmetic,
-- as { at, op }: a quoted `<<` or `>` is Elixir or text, not shell, and in
-- `((...))` they are operators on numbers. `$'...'` quotes with backslash
-- escapes, as double quotes do.
local function operators(code)
  local found, i, state, arithmetic = {}, 1, nil, 0
  while i <= #code do
    local c = code:sub(i, i)
    if state == "'" then
      if c == "'" then state = nil end
    elseif state == '"' or state == "$'" then
      if c == "\\" then
        i = i + 1
      elseif (state == '"' and c == '"') or (state == "$'" and c == "'") then
        state = nil
      end
    elseif c == "\\" then
      i = i + 1
    elseif c == "$" and code:sub(i + 1, i + 1) == "'" then
      state, i = "$'", i + 1
    elseif c == "'" or c == '"' then
      state = c
    elseif c == "#" and (i == 1 or code:sub(i - 1, i - 1):match("%s")) then
      break
    elseif code:sub(i, i + 1) == "((" then
      arithmetic, i = arithmetic + 1, i + 1
    elseif code:sub(i, i + 1) == "))" and arithmetic > 0 then
      arithmetic, i = arithmetic - 1, i + 1
    elseif arithmetic > 0 then
      -- An operator on numbers.
    elseif code:sub(i, i + 1) == "<<" and code:sub(i + 2, i + 2) ~= "<" then
      found[#found + 1] = { at = i + 2, op = "<<" }
      i = i + 1
    elseif c == ">" then
      local op = code:sub(i + 1, i + 1) == ">" and ">>" or ">"
      local before = i > 1 and code:sub(i - 1, i - 1) or ""
      local after = code:sub(i + #op, i + #op)
      if before ~= "-" and before ~= "|" and before ~= "=" and before ~= "<" and after ~= "=" and after ~= "&" then
        found[#found + 1] = { at = i + #op, op = op }
      end
      i = i + #op - 1
    end
    i = i + 1
  end
  return found
end

-- The targets of the line's redirections and tees, each with whether it
-- appends.
local function writes(code)
  local found = {}
  for _, o in ipairs(operators(code)) do
    if o.op ~= "<<" then
      local target = code:match("^%s*([^%s;|&)<]+)", o.at)
      if target then found[#found + 1] = { target = target, append = o.op == ">>" } end
    end
  end
  for target in code:gmatch("tee%s+([^%s;|&)]+)") do
    if target == "-a" then target = code:match("tee%s+%-a%s+([^%s;|&)]+)") end
    if target then found[#found + 1] = { target = target, append = true } end
  end
  return found
end

-- Whether the comment line before the command that line n is part of (the
-- command starts after the last line not ending in a backslash) exempts it.
local function exempted(lines, n)
  local start = n
  while start > 1 and lines[start - 1]:match("\\%s*$") do start = start - 1 end
  local comment = lines[start - 1]
  local group = comment and comment:match("^%s*# parser corpus: captured ([%w%-]+)$")
  if group then
    local dir = out .. "/generated/" .. group
    local sample = io.open(dir .. "/.captured")
    if not sample then
      errors[#errors + 1] = "missing generated Elixir input group " .. group
    else
      sample:close()
      captured = captured + 1
    end
    return true
  end
  return comment and comment:match("^%s*# parser corpus: not compared, %S") ~= nil
end

local function mkdir_p(path)
  assert(os.execute("mkdir -p '" .. path:gsub("'", "'\\''") .. "'") == 0, "mkdir " .. path)
end

for k = 3, #arg do
  local path = arg[k]
  local relative = path:sub(1, #root + 1) == root .. "/" and path:sub(#root + 2) or path
  local lines = {}
  for line in io.lines(path) do lines[#lines + 1] = line end
  local n = 1
  while n <= #lines do
    local line = lines[n]
    local code = line:match("^%s*#") and "" or line
    local dash, quote, delim
    for _, o in ipairs(operators(code)) do
      if o.op == "<<" and not delim then
        dash, quote, delim = code:match("^(%-?)%s*(['\"]?)([%a_][%w_]*)['\"]?", o.at)
      end
    end
    local elixir
    for _, w in ipairs(writes(code)) do
      local target = elixir_target(w.target)
      if target then elixir = elixir or { target = target, append = w.append } end
    end
    local taken = elixir and delim and quote ~= "" and dash == "" and not elixir.append
      and code:match("^%s*cat%s") ~= nil
    if elixir and not taken then
      if exempted(lines, n) then
        exempt = exempt + 1
      else
        errors[#errors + 1] = string.format(
          "%s:%d: writes Elixir other than as a quoted heredoc that cat writes whole: %s", relative, n, line)
      end
    end
    if delim then
      local body, last = {}, nil
      for m = n + 1, #lines do
        local text = dash == "-" and lines[m]:gsub("^\t+", "") or lines[m]
        if text == delim then
          last = m
          break
        end
        body[#body + 1] = lines[m]
      end
      if not last then
        errors[#errors + 1] = string.format("%s:%d: heredoc %s has no end", relative, n, delim)
        break
      end
      if taken then
        local dir = out .. "/" .. relative
        mkdir_p(dir)
        local ext = elixir.target:match("%.(exs?)$")
        local f = assert(io.open(string.format("%s/%d.%s", dir, n, ext), "w"))
        f:write(table.concat(body, "\n"), #body > 0 and "\n" or "")
        f:close()
        written = written + 1
      end
      n = last + 1
    else
      n = n + 1
    end
  end
end

for _, e in ipairs(errors) do io.stderr:write(e, "\n") end
if #errors > 0 then
  io.stderr:write(#errors, " writes of Elixir that the parser corpus cannot read\n")
  os.exit(1)
end
print(string.format("%d heredocs of Elixir from %d scripts; %d captured writes, %d writes not compared, each with its reason", written, #arg - 2, captured, exempt - captured))
