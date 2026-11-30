-- Zathura needs a reverse SyncTeX command that targets this Neovim instance.
-- The server socket only exists for interactive instances; headless test runs
-- start one explicitly in before_init.
local function before_init(_, config)
	local server = vim.v.servername
	if server == "" then
		server = vim.fn.serverstart()
	end
	if not server or server == "" then
		return
	end
	local settings = config.settings and config.settings.texlab
	if not settings then
		return
	end
	settings.forwardSearch = settings.forwardSearch or {}
	settings.forwardSearch.executable = "zathura"
	local inverse = "luaeval('(function() vim.cmd.edit(vim.fn.fnameescape(_A[1])); "
		.. "vim.api.nvim_win_set_cursor(0, {_A[2], 0}); return true end)()', ['%{input}', %{line}])"
	settings.forwardSearch.args = {
		"--synctex-forward",
		"%l:1:%f",
		"--synctex-editor-command",
		("%s --server %s --remote-expr %s"):format(
			vim.fn.shellescape(vim.v.progpath),
			vim.fn.shellescape(server),
			vim.fn.shellescape(inverse)
		),
		"%p",
	}
end

return {
	config = {
		before_init = before_init,
		settings = {
			texlab = {
				build = {
					onSave = false,
					forwardSearchAfter = false,
					args = { "-pdf", "-interaction=nonstopmode", "-synctex=1", "%f" },
				},
				forwardSearch = {
					executable = "zathura",
					args = { "--synctex-forward", "%l:1:%f", "%p" },
				},
				bibtexFormatter = "texlab",
				chktex = { onOpenAndSave = true, onEdit = false },
				diagnosticsDelay = 300,
				formatterLineLength = 100,
				inlayHints = { labelDefinitions = true, labelReferences = true },
			},
		},
	},
}
