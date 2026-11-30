-- Session naming: per-cwd + git-branch hashed names, with the pre-hash '%'
-- names still readable. The branch lookup is cached and invalidated on
-- directory/shell events, so saving does not fork git on every write.
local M = {}

local branch_cache = {} ---@type table<string, string|false>

local function session_dir()
	return vim.fn.stdpath("state") .. "/sessions"
end

-- Resolve the current git branch for a cwd without forking on every call.
-- A false cache entry means "checked, not a git repo".
local function current_branch(cwd)
	cwd = cwd or vim.fn.getcwd()
	if vim.fn.executable("git") == 0 then
		return nil
	end
	local cached = branch_cache[cwd]
	if cached ~= nil then
		return cached or nil
	end
	local ok, result = pcall(function()
		return vim.system({ "git", "-C", cwd, "branch", "--show-current" }, { text = true }):wait()
	end)
	local value = (ok and result and result.code == 0 and vim.trim(result.stdout)) or ""
	branch_cache[cwd] = value ~= "" and value or false
	return value ~= "" and value or nil
end

local function is_default_branch(branch_name)
	return not branch_name or branch_name == "" or branch_name == "main" or branch_name == "master"
end

-- Hash cwd + branch so unusual characters and the legacy '%' encoding never
-- collide (for example, /a/b and /a%b used to share a file).
local function session_name(cwd, branch_name)
	if is_default_branch(branch_name) then
		branch_name = ""
	end
	return vim.fn.sha256(vim.json.encode({ cwd, branch_name })) .. ".vim"
end

-- Filenames of the pre-hash plugin; still read, never written.
local function legacy_session_name(cwd, branch_name)
	local function encode(value)
		return (value:gsub("[\\/:]+", "%%"))
	end
	local name = encode(cwd)
	if not is_default_branch(branch_name) then
		name = name .. "%%" .. encode(branch_name)
	end
	return name .. ".vim"
end

local function session_path(name)
	return session_dir() .. "/" .. name
end

local function current_name()
	return session_name(vim.fn.getcwd(), current_branch())
end

-- Restore order: this branch, then the branch-less (main) session for the same
-- cwd, each first under the hashed name and then under the legacy name.
local function restore_candidate()
	local cwd = vim.fn.getcwd()
	local branch_name = current_branch(cwd)
	local names = { session_name(cwd, branch_name), legacy_session_name(cwd, branch_name) }
	if not is_default_branch(branch_name) then
		names[#names + 1] = session_name(cwd, nil)
		names[#names + 1] = legacy_session_name(cwd, nil)
	end
	for _, name in ipairs(names) do
		local path = session_path(name)
		if vim.fn.filereadable(path) == 1 then
			return path
		end
	end
end

-- Newest `*.vim` file in the session directory; leftovers such as
-- `*.vim.tmp.*` and project-local Session.vim files are ignored.
local function latest_session()
	local newest_path, newest_mtime = nil, -1
	for name, kind in vim.fs.dir(session_dir()) do
		if kind == "file" and name:match("%.vim$") then
			local path = session_path(name)
			local stat = vim.uv.fs_stat(path)
			local stamp = stat and stat.mtime.sec * 1000000000 + stat.mtime.nsec
			if stamp and stamp > newest_mtime then
				newest_path, newest_mtime = path, stamp
			end
		end
	end
	return newest_path
end

function M.path(name)
	return session_path(name)
end

function M.dir()
	return session_dir()
end

M.current_name = current_name
M.restore_candidate = restore_candidate
M.latest = latest_session

function M.reset()
	branch_cache = {}
end

return M
