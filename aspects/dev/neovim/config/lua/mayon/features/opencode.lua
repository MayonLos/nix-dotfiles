-- OpenCode v2 bridge: the wrapper-provided `opencode` TUI starts/attaches to
-- the background daemon, and opencode.nvim discovers that daemon. Keep the
-- terminal in Snacks so it follows the workspace palette and can be toggled.
local M = {}

local command = "opencode"

local win = {
	position = "right",
	enter = false,
}

function M.setup()
	vim.g.opencode_opts = {
		server = {
			start = function()
				require("snacks").terminal.open(command, { win = win })
			end,
		},
	}
end

function M.toggle()
	require("snacks").terminal.toggle(command, { win = win })
end

return M
