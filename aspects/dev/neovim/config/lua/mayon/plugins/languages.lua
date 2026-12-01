-- The LSP graph is started for the first document whose filetype has a
-- configured server. A document that no server would attach to (plain text,
-- scratch notes, tool buffers) must not pay for the vim.lsp module graph during
-- startup; it still gets the fold surface, which does not touch vim.lsp.
-- nvim-lspconfig has no lz.n trigger: this single FileType gate starts it by
-- name when needed, so a later language buffer still initializes exactly once.
local lsp_filetypes = nil
local lsp_started = false
local folds_started = false

local function ordinary(buf)
	return vim.bo[buf].buftype == "" and vim.bo[buf].filetype ~= "" and vim.bo[buf].filetype ~= "bigfile"
end

local function has_configured_server(filetype)
	if not lsp_filetypes then
		lsp_filetypes = {}
		for _, name in ipairs(require("mayon.generated.languages").lsp_filetypes or {}) do
			lsp_filetypes[name] = true
		end
	end
	return lsp_filetypes[filetype] == true
end

local group = vim.api.nvim_create_augroup("MayonLspLoader", { clear = true })
vim.api.nvim_create_autocmd("FileType", {
	group = group,
	-- Nested like the lz.n event handler it replaces: vim.lsp.enable() has to
	-- see the current buffer through doautoall().
	nested = true,
	callback = function(event)
		if not ordinary(event.buf) then
			return
		end
		if not folds_started then
			folds_started = true
			require("mayon.features.folds").setup()
		end
		if lsp_started or not has_configured_server(vim.bo[event.buf].filetype) then
			return
		end
		lsp_started = true
		vim.api.nvim_clear_autocmds({ group = group })
		require("lz.n").trigger_load("nvim-lspconfig")
	end,
})

return {
	{
		"nvim-lspconfig",
		lazy = true,
		after = function()
			require("mayon.lsp").setup()
			require("mayon.features.folds").setup()
		end,
	},
	{
		"trouble.nvim",
		cmd = "Trouble",
		after = function()
			require("mayon.features.diagnostic_panel").setupTrouble()
		end,
	},
}
