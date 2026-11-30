-- Session persistence: guarded :mksession writes through mini.sessions, the
-- exit-only tool window/tab cleanup and the mtime concurrency guard. Naming is
-- resolved by sessions/naming.lua; restore is sessions/restore.lua.
local M = {}
local naming = require("mayon.features.sessions.naming")

local has_mini = false
local mini ---@type table|nil
local save_disabled = false

local function notify(message, level)
	vim.notify("Session: " .. message, level or vim.log.levels.INFO)
end

local function has_modified_buffer()
	for _, buf in ipairs(vim.api.nvim_list_bufs()) do
		if vim.api.nvim_buf_is_loaded(buf) and vim.bo[buf].modified then
			return true
		end
	end
	return false
end

local function has_file_buffer()
	local util = require("mayon.util")
	for _, buf in ipairs(vim.api.nvim_list_bufs()) do
		if vim.api.nvim_buf_is_loaded(buf) and util.is_file_document(buf) then
			return true
		end
	end
	return false
end

-- Close AI and tool windows. Only used by the exit autosave, where changing
-- the layout is harmless; buffers are untouched.
local function close_tool_windows()
	local util = require("mayon.util")
	for _, win in ipairs(vim.api.nvim_list_wins()) do
		if vim.api.nvim_win_is_valid(win) and vim.api.nvim_win_get_config(win).relative == "" then
			local buf = vim.api.nvim_win_get_buf(win)
			if not util.is_document(buf) then
				pcall(vim.api.nvim_win_close, win, false)
			end
		end
	end
end

-- Close tabs without a file document. mksession skips nofile/terminal windows
-- but still writes an empty placeholder for a tab made only of them; this
-- removes those before the exit write and again after a restore.
local function close_tool_tabs()
	local util = require("mayon.util")
	local current = vim.api.nvim_get_current_tabpage()
	for _, tabpage in ipairs(vim.api.nvim_list_tabpages()) do
		local has_document = false
		for _, win in ipairs(vim.api.nvim_tabpage_list_wins(tabpage)) do
			if
				vim.api.nvim_win_get_config(win).relative == ""
				and util.is_file_document(vim.api.nvim_win_get_buf(win))
			then
				has_document = true
				break
			end
		end
		if not has_document and #vim.api.nvim_list_tabpages() > 1 and vim.api.nvim_tabpage_is_valid(tabpage) then
			pcall(vim.cmd.tabclose, vim.api.nvim_tabpage_get_number(tabpage))
		end
	end
	if vim.api.nvim_tabpage_is_valid(current) then
		vim.api.nvim_set_current_tabpage(current)
	end
end

-- mksession saves every listed buffer, including hidden tool buffers that were
-- never opened in a window. Hide them for the duration of the write and put the
-- user's buffer list back afterwards.
local function suspend_tool_buffers()
	local util = require("mayon.util")
	local suspended = {}
	for _, buf in ipairs(vim.api.nvim_list_bufs()) do
		if
			vim.api.nvim_buf_is_valid(buf)
			and vim.api.nvim_buf_is_loaded(buf)
			and vim.bo[buf].buflisted
			and not util.is_document(buf)
		then
			suspended[#suspended + 1] = buf
			vim.bo[buf].buflisted = false
		end
	end
	return suspended
end

local function restore_tool_buffers(suspended)
	for _, buf in ipairs(suspended) do
		if vim.api.nvim_buf_is_valid(buf) then
			vim.bo[buf].buflisted = true
		end
	end
end

-- Another Neovim instance on the same project may write this session file.
-- Remember the mtime this instance last saw and never overwrite a newer one.
local mtime_baselines = {}
local function mtime(path)
	local stat = vim.uv.fs_stat(path)
	return stat and (stat.mtime.sec * 1000000000 + stat.mtime.nsec) or false
end

function M.save(force, exiting)
	if save_disabled then
		return false
	end
	if not has_file_buffer() or has_modified_buffer() then
		return false
	end
	if #vim.api.nvim_list_uis() == 0 and not force then
		return false
	end
	if exiting then
		close_tool_tabs()
		close_tool_windows()
	end
	local path = naming.path(naming.current_name())
	if mtime_baselines[path] == nil then
		mtime_baselines[path] = mtime(path)
	end
	if mtime(path) ~= mtime_baselines[path] then
		notify("save skipped because this session changed in another Neovim instance", vim.log.levels.WARN)
		return false
	end
	vim.fn.mkdir(naming.dir(), "p")
	local suspended = suspend_tool_buffers()
	local ok, err
	if has_mini then
		ok, err = pcall(mini.write, naming.current_name(), { force = true, verbose = false })
	else
		ok, err = pcall(vim.cmd, "mksession! " .. vim.fn.fnameescape(path))
	end
	restore_tool_buffers(suspended)
	if not ok then
		notify("could not save session: " .. tostring(err), vim.log.levels.ERROR)
		return false
	end
	mtime_baselines[path] = mtime(path)
	return true
end

function M.notify(message, level)
	notify(message, level)
end

function M.has_modified_buffer()
	return has_modified_buffer()
end

function M.close_tool_tabs()
	close_tool_tabs()
end

function M.remember_mtime(path)
	mtime_baselines[path] = mtime(path)
end

function M.disable()
	save_disabled = true
	notify("automatic save disabled for this instance")
end

-- Pack the optional mini.sessions payload and keep the serialization options;
-- without it, save falls back to a plain :mksession of the same file.
function M.setup_mini()
	local ok, loaded = pcall(function()
		require("mayon.config.loader").pack("mini.sessions")
		return require("mini.sessions")
	end)
	has_mini = ok
	if ok then
		mini = loaded
		mini.setup({
			directory = naming.dir(),
			-- Project-local Session.vim files are not ours to pick up or write.
			file = "",
			-- bootstrap/dashboard own the restore decision and VimLeavePre owns
			-- saving, so the tool-window close runs only before the exit write.
			autoread = false,
			autowrite = false,
			force = { read = false, write = true, delete = false },
			verbose = { read = false, write = false, delete = false },
		})
	end
end

return M
