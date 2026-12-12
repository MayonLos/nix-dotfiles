-- OpenCode bridge: the CLI is installed by the AI-agents feature and the
-- plugin talks to an `opencode --port` server. Start/keep that server in a
-- Snacks terminal so the TUI follows the workspace palette and can be shown
-- or hidden without leaving the editor.
local M = {}

local command = "opencode --port"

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
