-- Session restore: source the mksession file directly (MiniSessions.read runs
-- %bwipeout! and would kill terminals/AI buffers), plus the last-session and
-- auto-restore entry points used by bootstrap and the dashboard.
local M = {}
local naming = require("mayon.features.sessions.naming")
local store = require("mayon.features.sessions.store")

-- Source the session file directly. The mksession script itself runs
-- `silent only`/`tabonly`, so hidden terminals and unlisted AI buffers survive.
local function read_session(path)
	if store.has_modified_buffer() then
		store.notify("load skipped because a buffer has unsaved changes", vim.log.levels.WARN)
		return false
	end
	if not path then
		store.notify("no session found for this directory", vim.log.levels.WARN)
		return false
	end
	local entry = vim.api.nvim_get_current_buf()
	local hidden = vim.bo[entry].bufhidden
	-- Native mksession remembers a blank entry buffer and bwipes it at the
	-- end. bufhidden=wipe can delete it earlier, causing E517 on restore.
	local blank_entry = vim.api.nvim_buf_get_name(entry) == ""
		and not vim.bo[entry].modified
		and vim.api.nvim_buf_line_count(entry) == 1
		and vim.api.nvim_buf_get_lines(entry, 0, 1, false)[1] == ""
	if blank_entry then
		vim.bo[entry].bufhidden = "hide"
	end
	local ok, err = pcall(function()
		vim.cmd("silent source " .. vim.fn.fnameescape(path))
		store.close_tool_tabs()
	end)
	if blank_entry and vim.api.nvim_buf_is_valid(entry) then
		vim.bo[entry].bufhidden = hidden
	end
	if not ok then
		store.notify("could not restore session: " .. tostring(err), vim.log.levels.ERROR)
		return false
	end
	vim.v.this_session = path
	store.remember_mtime(path)
	return true
end

local function load()
	return read_session(naming.restore_candidate())
end

local function last()
	if store.has_modified_buffer() then
		store.notify("load skipped because a buffer has unsaved changes", vim.log.levels.WARN)
		return false
	end
	local path = naming.latest()
	if not path then
		store.notify("no saved sessions", vim.log.levels.WARN)
		return false
	end
	return read_session(path)
end

-- Auto-restore from an empty startup: bootstrap calls this once after the UI
-- frame. An explicit argv or unsaved state always wins over the saved session.
function M.auto_restore()
	if vim.fn.argc() > 0 then
		return false
	end
	local buf = vim.api.nvim_get_current_buf()
	local dashboard = vim.bo[buf].filetype == "snacks_dashboard"
	if
		(not dashboard and vim.bo[buf].buftype ~= "")
		or vim.api.nvim_buf_get_name(buf) ~= ""
		or vim.bo[buf].modified
	then
		return false
	end
	local path = naming.restore_candidate()
	if not path then
		return false
	end
	if dashboard then
		-- Snacks dashboards are unlisted nofile buffers. Replace the visible
		-- dashboard before sourcing so it cannot survive as an extra tab.
		local scratch = vim.api.nvim_create_buf(false, true)
		vim.api.nvim_win_set_buf(0, scratch)
		-- Switching away can let the dashboard dispose of its buffer itself.
		if vim.api.nvim_buf_is_valid(buf) then
			vim.api.nvim_buf_delete(buf, { force = true })
		end
	end
	return read_session(path)
end

M.load = load
M.last = last

return M
