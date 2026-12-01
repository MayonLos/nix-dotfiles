-- Native completion installs insert-mode keys and per-client completion; neither
-- is needed to display or read a document. Loading it on InsertEnter keeps the
-- vim.lsp graph out of the first-document path, while lsp/attach.lua still
-- requires the module when a language server attaches (that is what enables
-- completion for the buffer before the first keystroke).
local function setup()
	require("mayon.features.completion").setup()
end

vim.api.nvim_create_autocmd("InsertEnter", {
	group = vim.api.nvim_create_augroup("MayonNativeCompletionLoader", { clear = true }),
	once = true,
	callback = setup,
})

return {}
