-- LSP setup entry point. `mayon.lsp.setup()` is the stable public API; the
-- lifecycle pieces live in sibling modules so each has one owner.
local M = {}

function M.setup()
	vim.api.nvim_create_autocmd("LspAttach", {
		group = vim.api.nvim_create_augroup("NativeLspAttach", { clear = true }),
		callback = require("mayon.lsp.attach").attach,
	})
	require("mayon.ui.floats").setup()
	require("mayon.lsp.capabilities").setup()
	require("mayon.lsp.servers").setup()
	require("mayon.lsp.commands.texlab").setup()
	require("mayon.features.ai_completion").copilot_setup()
	-- Parameter names are opt-in with <leader>uh.
	vim.lsp.inlay_hint.enable(false)
	require("mayon.lsp.diagnostics").setup()
	require("mayon.lsp.progress").setup()
	require("mayon.lsp.keymaps").setup()
end

return M
