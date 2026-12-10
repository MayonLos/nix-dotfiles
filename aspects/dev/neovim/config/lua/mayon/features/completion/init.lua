-- Native LSP completion for 0.12.7: the module umbrella.
--
-- The menu lifecycle lives in completion/menu.lua, the acceptance contract in
-- completion/accept.lua, the AI bridge in completion/ai.lua and the docs /
-- signature presentation in completion/ui.lua. This module keeps the public
-- function names, the repository C++ snippet source and the item conversion,
-- and installs the insert-mode keymap contract.
local M = {}
local ready = false
local util = require("mayon.util")
local accept = require("mayon.features.completion.accept")
local ai = require("mayon.features.completion.ai")
local menu = require("mayon.features.completion.menu")
local ui = require("mayon.features.completion.ui")

local snippets
local snippet_prefixes

-- Repository C++ snippets ------------------------------------------------------

local function load_snippets()
	if snippets then
		return snippets
	end
	local paths = vim.api.nvim_get_runtime_file("snippets/cpp.json", true)
	local path = paths[1] or (vim.fn.stdpath("config") .. "/snippets/cpp.json")
	local file = assert(io.open(path, "r"), "missing repository C++ snippets: " .. path)
	local ok, decoded = pcall(vim.json.decode, file:read("*a"))
	file:close()
	assert(ok, "invalid C++ snippets JSON: " .. tostring(decoded))
	snippets, snippet_prefixes = {}, {}
	for _, entry in pairs(decoded) do
		local body = entry.body
		if type(body) == "table" then
			body = table.concat(body, "\n")
		end
		assert(type(entry.prefix) == "string" and type(body) == "string", "invalid C++ snippet entry")
		snippets[entry.prefix] = body
		table.insert(snippet_prefixes, entry.prefix)
	end
	table.sort(snippet_prefixes)
	return snippets
end

local function snippet_complete(findstart, base)
	if findstart == 1 then
		local line = vim.api.nvim_get_current_line()
		local start_col = math.max(0, vim.fn.col(".") - 1)
		while start_col > 0 and line:sub(start_col, start_col):match("[%w_]") do
			start_col = start_col - 1
		end
		return start_col
	end
	local items = {}
	for _, prefix in ipairs(snippet_prefixes or vim.tbl_keys(load_snippets())) do
		if prefix:find(base, 1, true) == 1 then
			table.insert(items, {
				word = prefix,
				abbr = prefix,
				menu = "[C++ snippet]",
				info = snippets[prefix],
				user_data = vim.json.encode({ mayon_snippet = prefix }),
			})
		end
	end
	return items
end

local function expand_completed_snippet()
	local item = vim.v.completed_item
	if not item or type(item.user_data) ~= "string" or item.user_data == "" then
		return
	end
	local ok, data = pcall(vim.json.decode, item.user_data)
	local body = ok and data.mayon_snippet and load_snippets()[data.mayon_snippet]
	if not body then
		return
	end
	local cursor = vim.api.nvim_win_get_cursor(0)
	local start_col = math.max(0, cursor[2] - #item.word)
	vim.api.nvim_buf_set_text(0, cursor[1] - 1, start_col, cursor[1] - 1, cursor[2], {})
	vim.api.nvim_win_set_cursor(0, { cursor[1], start_col })
	vim.snippet.expand(body)
end

-- Item conversion (kind icons + detail truncation) ----------------------------

local kind_names = vim.lsp.protocol.CompletionItemKind
local kind_icons = require("mayon.kinds")

local function truncate_display_width(text, max_width)
	if vim.fn.strdisplaywidth(text) <= max_width then
		return text
	end
	local prefix = ""
	for count = 1, vim.fn.strchars(text) do
		local candidate = vim.fn.strcharpart(text, 0, count)
		if vim.fn.strdisplaywidth(candidate .. "…") > max_width then
			break
		end
		prefix = candidate
	end
	return prefix .. "…"
end

local function convert(item)
	local kind = kind_names[item.kind] or "Text"
	local detail = item.detail and vim.trim(item.detail:gsub("\n.*", "")) or ""
	detail = truncate_display_width(detail, 48)
	return {
		abbr = item.label,
		kind = kind_icons[kind] or "",
		kind_hlgroup = "MayonCompletion" .. kind,
		menu = detail ~= "" and detail or kind,
	}
end

M.tab = accept.tab
M.enter = accept.enter
M.attach = menu.attach
M.convert = convert
M.snippet_complete = snippet_complete
M.scroll = ui.scroll

function M.setup()
	if ready then
		return
	end
	ready = true
	vim.o.pumborder = util.border
	vim.o.pumblend = 0
	ui.setup()
	menu.setup({ expand_snippet = expand_completed_snippet })

	vim.keymap.set("i", "<C-Space>", function()
		if vim.fn.pumvisible() == 1 then
			return
		end
		local buf = vim.api.nvim_get_current_buf()
		menu.reset(buf)
		if vim.lsp.completion then
			vim.lsp.completion.get()
		end
	end, { desc = "Trigger Native Completion" })
	vim.keymap.set("i", "<C-y>", function()
		return "<C-y>"
	end, { expr = true, desc = "Accept Completion" })
	vim.keymap.set("i", "<CR>", function()
		local visible = vim.fn.pumvisible() == 1
		local selected = vim.fn.complete_info({ "selected" }).selected
		if visible and selected and selected >= 0 then
			return "<C-y>"
		end
		local pairs = package.loaded["nvim-autopairs"]
		return pairs and pairs.autopairs_cr() or M.enter(visible, selected)
	end, { expr = true, desc = "Accept Completion or Insert Newline" })
	vim.keymap.set("i", "<Tab>", function()
		return M.tab()
	end, { expr = true, desc = "Accept Completion, Jump Snippet, or AI" })
	vim.keymap.set("i", "<C-Right>", accept.accept_word, { expr = true, desc = "Accept AI Word" })
	vim.keymap.set("i", "<M-l>", accept.accept_word, { expr = true, desc = "Accept AI Word" })
	vim.keymap.set("i", "<M-]>", function()
		ai.step("next")
		return ""
	end, { expr = true, desc = "Show Next AI Completion" })
	vim.keymap.set("i", "<M-[>", function()
		ai.step("prev")
		return ""
	end, { expr = true, desc = "Show Prev AI Completion" })
	vim.keymap.set("i", "<C-]>", function()
		if ai.dismiss() then
			return ""
		end
		return vim.api.nvim_replace_termcodes("<C-]>", true, false, true)
	end, { expr = true, desc = "Dismiss AI Completion" })
	vim.keymap.set("i", "<Esc>", function()
		if vim.fn.pumvisible() == 1 then
			menu.suppress(vim.api.nvim_get_current_buf())
			return "<C-e>"
		end
		if ai.dismiss() then
			return ""
		end
		return vim.api.nvim_replace_termcodes("<Esc>", true, false, true)
	end, { expr = true, nowait = true, desc = "Close Completion or Exit Insert" })
	vim.keymap.set("i", "<S-Tab>", function()
		if vim.snippet.active({ direction = -1 }) then
			return "<Cmd>lua vim.snippet.jump(-1)<CR>"
		end
		return "<C-d>"
	end, { expr = true, desc = "Jump Back or Dedent" })
end

return M
