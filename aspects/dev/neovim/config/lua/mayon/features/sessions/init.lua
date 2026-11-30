-- Project sessions on top of mini.sessions.
--
-- mini.sessions owns :mksession serialization. This feature keeps only what is
-- specific to this config: per-cwd/branch naming (sessions/naming.lua), guarded
-- writes with tool buffer filtering and cross-instance mtime protection
-- (sessions/store.lua), and direct-source restore (sessions/restore.lua). The
-- public entry points (setup/load/last/save/path/disable/auto_restore) are
-- preserved for bootstrap and the dashboard.
local M = {}
local naming = require("mayon.features.sessions.naming")
local restore = require("mayon.features.sessions.restore")
local store = require("mayon.features.sessions.store")

local ready = false

function M.setup()
	if ready then
		return
	end
	ready = true
	naming.reset()
	-- Keep the pre-mini.sessions layout contract: windows, tabs, sizes and
	-- folds, without serializing every hidden buffer.
	vim.o.sessionoptions = "curdir,tabpages,winsize,folds"

	store.setup_mini()

	-- A checkout from a terminal, lazygit or :! must be seen before the exit
	-- autosave picks a session name.
	vim.api.nvim_create_autocmd({ "DirChanged", "FocusGained", "TermLeave", "ShellCmdPost" }, {
		callback = function()
			naming.reset()
		end,
	})

	M.load = restore.load
	M.last = restore.last
	M.save = function(force)
		return store.save(force, false)
	end
	M.path = function()
		return naming.path(naming.current_name())
	end
	M.disable = store.disable
	M.auto_restore = restore.auto_restore

	vim.api.nvim_create_autocmd("VimLeavePre", {
		callback = function()
			store.save(false, true)
		end,
	})
end

return M
