-- Git owns signs (gitsigns) and review surfaces (CodeDiff/Neogit). Gitsigns is
-- the most expensive first-document plugin, so it only loads for buffers inside
-- a working tree; other buffers get the same mappings with an explanatory hint.
local function loading()
	return require("lz.n").trigger_load("gitsigns.nvim")
end

local function git_root(bufnr)
	bufnr = (bufnr == nil or bufnr == 0) and vim.api.nvim_get_current_buf() or bufnr
	if not vim.api.nvim_buf_is_valid(bufnr) or vim.bo[bufnr].buftype ~= "" then
		return nil
	end
	if vim.bo[bufnr].filetype == "bigfile" or vim.api.nvim_buf_get_name(bufnr) == "" then
		return nil
	end
	return vim.fs.root(bufnr, { ".git" })
end

local function notify_outside_repository()
	vim.notify("当前缓冲区不属于 Git 仓库", vim.log.levels.INFO, { title = "Gitsigns" })
end

local function with_gitsigns(action)
	return function()
		if not git_root(0) then
			notify_outside_repository()
			return
		end
		loading()
		action(require("gitsigns"))
	end
end

local function map(mode, lhs, callback, desc)
	vim.keymap.set(mode, lhs, callback, { desc = desc })
end

local function install_mappings()
	map(
		"n",
		"]h",
		with_gitsigns(function(gs)
			gs.nav_hunk("next")
		end),
		"Jump to Next Hunk"
	)
	map(
		"n",
		"[h",
		with_gitsigns(function(gs)
			gs.nav_hunk("prev")
		end),
		"Jump to Prev Hunk"
	)
	map(
		"n",
		"<leader>gs",
		with_gitsigns(function(gs)
			gs.stage_hunk()
		end),
		"Stage or Unstage Hunk"
	)
	map(
		"v",
		"<leader>gs",
		with_gitsigns(function(gs)
			gs.stage_hunk({ vim.fn.line("."), vim.fn.line("v") })
		end),
		"Stage Selection"
	)
	map(
		"n",
		"<leader>gr",
		with_gitsigns(function(gs)
			gs.reset_hunk()
		end),
		"Reset Hunk"
	)
	map(
		"v",
		"<leader>gr",
		with_gitsigns(function(gs)
			gs.reset_hunk({ vim.fn.line("."), vim.fn.line("v") })
		end),
		"Reset Selection"
	)
	map(
		"n",
		"<leader>gS",
		with_gitsigns(function(gs)
			gs.stage_buffer()
		end),
		"Stage Buffer"
	)
	map(
		"n",
		"<leader>gR",
		with_gitsigns(function(gs)
			gs.reset_buffer()
		end),
		"Reset Buffer"
	)
	map(
		"n",
		"<leader>gp",
		with_gitsigns(function(gs)
			gs.preview_hunk_inline()
		end),
		"Preview Hunk"
	)
	map(
		"n",
		"<leader>gb",
		with_gitsigns(function(gs)
			gs.toggle_current_line_blame()
		end),
		"Toggle Line Blame"
	)
	map(
		"n",
		"<leader>gq",
		with_gitsigns(function(gs)
			gs.setqflist("all")
		end),
		"List All Hunks"
	)

	-- Review surfaces below own their own lazy loading through lz.n commands.
	vim.keymap.set("n", "<leader>gd", "<cmd>CodeDiff<cr>", { desc = "Review Workspace Diff" })
	vim.keymap.set("n", "<leader>gf", "<cmd>CodeDiff history %<cr>", { desc = "Show File History" })
	vim.keymap.set("n", "<leader>gD", function()
		vim.ui.input({ prompt = "比较工作区与提交或分支：", default = "HEAD~1" }, function(revision)
			if revision and revision ~= "" then
				vim.cmd({ cmd = "CodeDiff", args = { revision } })
			end
		end)
	end, { desc = "Compare with Revision" })
	vim.keymap.set("n", "<leader>gC", function()
		local file = vim.api.nvim_buf_get_name(0)
		if file == "" then
			vim.notify("冲突审阅需要当前文件", vim.log.levels.WARN)
			return
		end
		vim.cmd({ cmd = "CodeDiff", args = { "merge", file } })
	end, { desc = "Review File Conflicts" })
	vim.keymap.set("n", "<leader>gT", function()
		local left = vim.fn.getcwd()
		vim.ui.input({ prompt = "目录比较：左侧目录：", default = left, completion = "dir" }, function(first)
			if not first or first == "" then
				return
			end
			vim.ui.input({ prompt = "目录比较：右侧目录：", completion = "dir" }, function(second)
				if not second or second == "" then
					return
				end
				vim.cmd.packadd("nvim.difftool")
				vim.cmd({ cmd = "DiffTool", args = { first, second } })
			end)
		end)
	end, { desc = "Compare Directories" })
	vim.keymap.set({ "n", "v" }, "<leader>gB", function()
		require("snacks").gitbrowse()
	end, { desc = "Open File on Remote", silent = true })
end

install_mappings()

vim.api.nvim_create_autocmd({ "BufReadPost", "BufNewFile" }, {
	group = vim.api.nvim_create_augroup("MayonGitsigns", { clear = true }),
	callback = function(event)
		if git_root(event.buf) then
			loading()
		end
	end,
})

local function setup()
	require("gitsigns").setup({
		signs = {
			add = { text = "▎" },
			change = { text = "▎" },
			delete = { text = "▎" },
			topdelete = { text = "▎" },
			changedelete = { text = "▎" },
			untracked = { text = "▎" },
		},
		current_line_blame = false,
	})
end

return {
	-- No lz.n trigger: MayonGitsigns above loads it only for working trees.
	{ "gitsigns.nvim", lazy = true, after = setup },
	{
		"codediff.nvim",
		cmd = { "CodeDiff" },
		after = function()
			local palette = require("mayon.generated.theme").palette
			local theme = require("mayon.ui.theme")
			local blend = theme.blend
			-- The Nix package ships libvscode_diff.so (unversioned). Skip upstream's
			-- mutable auto-installer and let codediff's loader use its local fallback.
			vim.env.VSCODE_DIFF_NO_AUTO_INSTALL = "1"
			require("codediff").setup({
				highlights = {
					line_insert = blend(palette.green, palette.bg, 0.12),
					line_delete = blend(palette.red, palette.bg, 0.12),
					char_insert = blend(palette.green, palette.bg, 0.18),
					char_delete = blend(palette.red, palette.bg, 0.18),
					conflict_sign = "DiagnosticSignWarn",
					conflict_sign_resolved = "Comment",
					conflict_sign_accepted = "DiagnosticSignOk",
					conflict_sign_rejected = "DiagnosticSignError",
				},
				diff = { layout = "side-by-side" },
				explorer = {
					position = "left",
					width = 30,
					view_mode = "tree",
					icons = { folder_closed = "", folder_open = "" },
				},
			})
			-- codediff resolves its configured colors to backgrounds only; the
			-- foregrounds live in theme.lua. Re-apply the theme after setup and
			-- after codediff's own ColorScheme hook so both fg and bg survive.
			theme.refresh()
			vim.api.nvim_create_autocmd("ColorScheme", {
				group = vim.api.nvim_create_augroup("MayonCodeDiffTheme", { clear = true }),
				callback = theme.refresh,
			})
		end,
	},
	{
		"neogit",
		cmd = "Neogit",
		after = function()
			require("neogit").setup({
				kind = "floating",
				commit_editor = { kind = "floating" },
				log_view = { kind = "floating" },
				popup = { kind = "floating" },
			})
		end,
	},
}
