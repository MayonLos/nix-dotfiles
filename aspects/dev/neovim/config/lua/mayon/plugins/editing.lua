-- Editing plugins. Each one loads from its own trigger: the previous flash
-- `before` hook packed five unrelated plugins for the first document, which
-- dominated the first-file startup cost (see .work/nvim-refactor-plan.md P2).
local function setup_surround()
	require("nvim-surround").setup({})
end

local function setup_flash()
	require("flash").setup({})
	vim.keymap.set({ "n", "o" }, "s", function()
		require("flash").jump()
	end, { desc = "Jump with Flash" })
end

local function setup_context()
	require("treesitter-context").setup({
		enable = false,
		max_lines = 3,
		multiline_threshold = 1,
		trim_scope = "outer",
		mode = "cursor",
		on_attach = function(buf)
			return not vim.tbl_contains({ "markdown", "codecompanion" }, vim.bo[buf].filetype)
		end,
		zindex = 20,
	})
end

local function textobject_move(method, query)
	return function()
		require("nvim-treesitter-textobjects.move")[method](query, "textobjects")
	end
end

local function setup_textobjects()
	require("nvim-treesitter-textobjects").setup({
		select = { lookahead = true },
		move = { set_jumps = true },
	})
end

-- mini.ai owns every a/i textobject. Tree-sitter queries keep the previous
-- f/c/l/i meanings; mini.ai's own `a` (argument) matches the old query result
-- and also works without a parser. It adds q (quote), b (bracket), t (tag),
-- F (call), g (buffer) and count/next-search on all of them. Next/last use
-- aN/aL so al/il stay loops and Neovim's an/in node selection is untouched.
local function setup_ai()
	local ai = require("mini.ai")
	local ts = ai.gen_spec.treesitter
	ai.setup({
		n_lines = 500,
		custom_textobjects = {
			f = ts({ a = "@function.outer", i = "@function.inner" }),
			c = ts({ a = "@class.outer", i = "@class.inner" }),
			l = ts({ a = "@loop.outer", i = "@loop.inner" }),
			i = ts({ a = "@conditional.outer", i = "@conditional.inner" }),
			F = ai.gen_spec.function_call(),
			g = function()
				local last = vim.fn.line("$")
				return { from = { line = 1, col = 1 }, to = { line = last, col = math.max(#vim.fn.getline(last), 1) } }
			end,
		},
		mappings = { around_next = "aN", inside_next = "iN", around_last = "aL", inside_last = "iL" },
	})
end

local function multicursor()
	return require("multicursor-nvim")
end

local function setup_multicursor()
	local mc = multicursor()
	mc.setup()
	-- These bindings only exist while multiple cursors are active.
	mc.addKeymapLayer(function(layer)
		layer({ "n", "x" }, "<left>", mc.prevCursor, { desc = "Move to Prev Cursor" })
		layer({ "n", "x" }, "<right>", mc.nextCursor, { desc = "Move to Next Cursor" })
		layer({ "n", "x" }, "<leader>mx", mc.deleteCursor, { desc = "Remove Main Cursor" })
		layer("n", "<esc>", function()
			if mc.cursorsEnabled() then
				mc.clearCursors()
			else
				mc.enableCursors()
			end
		end, { desc = "Clear Multicursor" })
	end)
end

-- Filetypes whose documents use surround and text objects. Tool, picker, panel
-- and dashboard filetypes are deliberately absent, so opening them loads no
-- editing plugin. `text` keeps surround available for plain documents.
local editing_filetypes = {
	"bash",
	"bibtex",
	"c",
	"cmake",
	"cpp",
	"css",
	"cuda",
	"diff",
	"gitcommit",
	"go",
	"gomod",
	"gosum",
	"html",
	"java",
	"javascript",
	"javascriptreact",
	"json",
	"jsonc",
	"kdl",
	"latex",
	"lua",
	"luadoc",
	"make",
	"markdown",
	"matlab",
	"nix",
	"python",
	"query",
	"regex",
	"rust",
	"scss",
	"sh",
	"sql",
	"svelte",
	"tex",
	"text",
	"toml",
	"tsx",
	"typescript",
	"typescriptreact",
	"typst",
	"vim",
	"vimdoc",
	"vue",
	"xml",
	"yaml",
}

local function setup_dial()
	local augend = require("dial.augend")
	require("dial.config").augends:register_group({
		default = {
			augend.integer.alias.decimal_int,
			augend.integer.alias.hex,
			augend.date.alias["%Y-%m-%d"],
			augend.date.alias["%Y/%m/%d"],
			augend.constant.alias.bool,
			augend.constant.alias.Bool,
			augend.semver.alias.semver,
			augend.constant.new({ elements = { "&&", "||" }, word = false, cyclic = true }),
			augend.constant.new({ elements = { "and", "or" } }),
			augend.constant.new({ elements = { "yes", "no" } }),
			augend.constant.new({ elements = { "on", "off" } }),
			augend.misc.alias.markdown_header,
		},
	})
end

-- Ctrl+a/x keep their builtin meaning, extended to booleans, dates, versions,
-- operators and Markdown headings. g-variants increment progressively.
local function dial(direction, mode)
	return function()
		require("dial.map").manipulate(direction, mode)
	end
end

-- Surround commands only make sense in ordinary documents. A single FileType
-- guard loads the plugin for the first matching buffer, keeping the autocmd
-- inventory flat (lz.n's ft handler registers each filetype as its own trigger).
vim.api.nvim_create_autocmd("FileType", {
	group = vim.api.nvim_create_augroup("MayonSurround", { clear = true }),
	callback = function(event)
		if vim.tbl_contains(editing_filetypes, vim.bo[event.buf].filetype) then
			require("lz.n").trigger_load("nvim-surround")
		end
	end,
})

return {
	{
		"dial.nvim",
		keys = {
			{ "<C-a>", dial("increment", "normal"), desc = "Increment" },
			{ "<C-x>", dial("decrement", "normal"), desc = "Decrement" },
			{ "g<C-a>", dial("increment", "gnormal"), desc = "Increment Progressively" },
			{ "g<C-x>", dial("decrement", "gnormal"), desc = "Decrement Progressively" },
			{ "<C-a>", dial("increment", "visual"), desc = "Increment", mode = "x" },
			{ "<C-x>", dial("decrement", "visual"), desc = "Decrement", mode = "x" },
			{ "g<C-a>", dial("increment", "gvisual"), desc = "Increment Progressively", mode = "x" },
			{ "g<C-x>", dial("decrement", "gvisual"), desc = "Decrement Progressively", mode = "x" },
		},
		after = setup_dial,
	},
	{
		"nvim-autopairs",
		event = "InsertEnter",
		after = function()
			require("nvim-autopairs").setup({ map_cr = false })
		end,
	},
	-- Loaded by the MayonSurround FileType guard below instead of an lz.n ft
	-- or event trigger, so the trigger inventory stays one autocmd.
	{ "nvim-surround", lazy = true, after = setup_surround },
	{
		"nvim-treesitter-textobjects",
		keys = {
			{
				"]m",
				textobject_move("goto_next_start", "@function.outer"),
				desc = "Jump to Next Function Start",
				mode = { "n", "x", "o" },
			},
			{
				"[m",
				textobject_move("goto_previous_start", "@function.outer"),
				desc = "Jump to Prev Function Start",
				mode = { "n", "x", "o" },
			},
			{
				"]M",
				textobject_move("goto_next_end", "@function.outer"),
				desc = "Jump to Next Function End",
				mode = { "n", "x", "o" },
			},
			{
				"[M",
				textobject_move("goto_previous_end", "@function.outer"),
				desc = "Jump to Prev Function End",
				mode = { "n", "x", "o" },
			},
			{
				"]]",
				textobject_move("goto_next_start", "@class.outer"),
				desc = "Jump to Next Class Start",
				mode = { "n", "x", "o" },
			},
			{
				"[[",
				textobject_move("goto_previous_start", "@class.outer"),
				desc = "Jump to Prev Class Start",
				mode = { "n", "x", "o" },
			},
			{
				"<leader>c]",
				function()
					require("nvim-treesitter-textobjects.swap").swap_next("@parameter.inner")
				end,
				desc = "Swap Parameter with Next",
			},
			{
				"<leader>c[",
				function()
					require("nvim-treesitter-textobjects.swap").swap_previous("@parameter.inner")
				end,
				desc = "Swap Parameter with Prev",
			},
		},
		after = setup_textobjects,
	},
	{
		-- a/i are the textobject prefixes in Visual and Operator-pending mode,
		-- so the first textobject use loads mini.ai and replays the key. The
		-- textobjects plugin supplies the f/c/l/i query files mini.ai reads.
		"mini.ai",
		keys = {
			{ "a", mode = { "x", "o" } },
			{ "i", mode = { "x", "o" } },
		},
		after = function()
			require("mayon.config.loader").pack("nvim-treesitter-textobjects")
			setup_ai()
		end,
	},
	{
		"nvim-treesitter-context",
		keys = {
			{
				"[c",
				function()
					require("treesitter-context").go_to_context(vim.v.count1)
				end,
				desc = "Jump to Parent Syntax",
			},
		},
		after = setup_context,
	},
	{
		"multicursor.nvim",
		keys = {
			{
				"<leader>mN",
				function()
					multicursor().matchAddCursor(-1)
				end,
				desc = "Add Cursor at Prev Match",
			},
			{
				"<leader>mn",
				function()
					multicursor().matchAddCursor(1)
				end,
				desc = "Add Cursor at Next Match",
			},
			{
				"<leader>ms",
				function()
					multicursor().matchSkipCursor(1)
				end,
				desc = "Skip Next Match",
			},
			{
				"<leader>mS",
				function()
					multicursor().matchSkipCursor(-1)
				end,
				desc = "Skip Prev Match",
			},
			{
				"<leader>mj",
				function()
					multicursor().lineAddCursor(1)
				end,
				desc = "Add Cursor to Next Line",
			},
			{
				"<leader>mk",
				function()
					multicursor().lineAddCursor(-1)
				end,
				desc = "Add Cursor to Prev Line",
			},
			{
				"<leader>ma",
				function()
					multicursor().matchAllAddCursors()
				end,
				desc = "Add Cursors to All Matches",
			},
			{
				"<leader>mt",
				function()
					multicursor().toggleCursor()
				end,
				desc = "Toggle Multicursor",
			},
			{
				"<leader>mq",
				function()
					multicursor().clearCursors()
				end,
				desc = "Clear Multicursor",
			},
			{
				"<leader>mg",
				function()
					multicursor().addCursorOperator()
				end,
				desc = "Add Cursor with Operator",
			},
		},
		after = setup_multicursor,
	},
	{
		"flash.nvim",
		event = { "BufReadPre", "BufNewFile" },
		after = setup_flash,
	},
}
