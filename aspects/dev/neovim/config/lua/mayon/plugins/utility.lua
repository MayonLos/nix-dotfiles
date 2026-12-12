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
}
