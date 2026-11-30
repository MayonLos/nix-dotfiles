local M = {}
local slow_filetypes = {}

local function autoformat_disabled(bufnr)
	return vim.g.disable_autoformat or vim.b[bufnr].disable_autoformat
end

local function setup()
	require("conform").setup({
		formatters = {
			latexindent = {
				command = "latexindent",
				args = { "-s", "-g", "/dev/null", "-" },
				stdin = true,
			},
		},
		formatters_by_ft = vim.tbl_extend("force", vim.deepcopy(require("mayon.generated.languages").formatters), {
			["_"] = { "squeeze_blanks", "trim_whitespace", "trim_newlines" },
		}),
		format_on_save = function(bufnr)
			local filetype = vim.bo[bufnr].filetype
			if filetype == "bigfile" or autoformat_disabled(bufnr) or slow_filetypes[filetype] then
				return
			end
			local function on_format(err)
				if err and err:match("timeout$") then
					slow_filetypes[filetype] = true
				end
			end
			return { timeout_ms = 200, lsp_format = "fallback" }, on_format
		end,
		format_after_save = function(bufnr)
			if autoformat_disabled(bufnr) or not slow_filetypes[vim.bo[bufnr].filetype] then
				return
			end
			return { lsp_format = "fallback" }
		end,
	})

	vim.api.nvim_create_user_command("FormatDisable", function()
		vim.g.disable_autoformat = true
	end, { desc = "Disable Format on Save" })
	vim.api.nvim_create_user_command("FormatEnable", function()
		vim.g.disable_autoformat = false
	end, { desc = "Enable Format on Save" })
end

-- conform registers format_on_save on BufWritePre when it loads. The first save
-- loads it from that event, and lz.n re-runs the event for autocmds registered
-- during the load, so the first save is still formatted (tests/save_hooks.lua).
-- Loading it with the first buffer would spend startup time on a plugin most
-- sessions only need at save time.
return {
	{
		"conform.nvim",
		event = "BufWritePre",
		cmd = { "FormatDisable", "FormatEnable" },
		after = setup,
	},
}
