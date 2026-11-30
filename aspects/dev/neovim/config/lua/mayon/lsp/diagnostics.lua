-- Diagnostic presentation. Signs get their shapes from mayon.ui.icons; inline
-- virtual text stays off and <leader>ll toggles native virtual_lines instead.
local M = {}
local util = require("mayon.util")

function M.setup()
	require("mayon.ui.icons").diagnostics()
	vim.diagnostic.config({
		virtual_text = false,
		virtual_lines = false,
		severity_sort = true,
		float = {
			border = util.border,
			source = "if_many",
			header = "",
			title = " diagnostics ",
			title_pos = "center",
		},
	})
	vim.keymap.set("n", "<leader>ll", function()
		local all = vim.diagnostic.config().virtual_lines == true
		vim.diagnostic.config({ virtual_lines = all and { current_line = true } or true })
	end, { desc = "Toggle Diagnostic Lines", silent = true })
end

return M
