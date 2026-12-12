local function todo_picker()
	-- Snacks 2.31 has no dedicated todo-comments source; keep the query editable.
	require("snacks").picker.grep({
		search = "\\b(TODO|FIX|FIXME|BUG|HACK|WARN|WARNING|XXX|PERF|OPTIM|NOTE|INFO|TEST|TESTING):",
		regex = true,
	})
end

return {
	{
		"grug-far.nvim",
		cmd = "GrugFar",
		after = function()
			require("grug-far").setup({ headerMaxWidth = 80, border = require("mayon.util").border })
		end,
	},
	{
		"which-key.nvim",
		event = "User MayonVeryLazy",
		after = function()
			require("mayon.ui.whichkey").setup()
			require("mayon.features.diagnostic_panel").setupQuickfix()
		end,
	},
	{
		"todo-comments.nvim",
		event = { "BufReadPost", "BufNewFile" },
		keys = {
			{ "<leader>xt", todo_picker, desc = "Find TODO comments" },
			{
				"]t",
				function()
					require("todo-comments").jump_next()
				end,
				desc = "Jump to next TODO",
			},
			{
				"[t",
				function()
					require("todo-comments").jump_prev()
				end,
				desc = "Jump to previous TODO",
			},
		},
		after = function()
			local palette = require("mayon.generated.theme").palette
			require("todo-comments").setup({
				colors = {
					error = { palette.red },
					warning = { palette.orange },
					info = { palette.blue },
					hint = { palette.cyan },
					test = { palette.green },
					default = { palette.purple },
				},
			})
		end,
	},
}
