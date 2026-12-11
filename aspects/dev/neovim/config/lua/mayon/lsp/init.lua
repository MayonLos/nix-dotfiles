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
	-- Parameter names stay opt-in with <leader>uh. Nvim 0.13 keeps inlay hints
	-- disabled per buffer by default through its capability marker; setting a
	-- global `enable(false)` would make the per-buffer toggle ineffective
	-- because the global marker dominates `is_enabled()`.

	require("mayon.lsp.diagnostics").setup()
	require("mayon.lsp.progress").setup()
	require("mayon.lsp.keymaps").setup()
end

return M
