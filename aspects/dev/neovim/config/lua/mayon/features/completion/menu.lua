-- Native LSP completion candidates for 0.13.0.
--
-- vim.lsp.completion's built-in autotrigger only fires on the server's
-- triggerCharacters (`.`, `:`, …). Typing an ordinary identifier never opens
-- the menu, so this module drives "popup while typing identifiers" with a
-- TextChangedI debounce (~100ms) that calls vim.lsp.completion.get(). The menu,
-- resolve and docs stay owned by core; this module owns the debounce, the stale
-- request guards and the client attach. Item conversion and the repository C++
-- snippet source are exported by the completion module itself.
local M = {}

local snippet_prefixes
local auto_timers = {}
local auto_trigger_delay = 100
local suppressed = {}
local epochs = {}
local cancel_guards = setmetatable({}, { __mode = "k" })

-- 0.13.0's core Client:cancel_request logs "Cannot find request with id X
-- whilst attempting to cancel" when the id is already gone, and still emits a
-- spurious $/cancelRequest. The completion aggregator's cancel_pending() can
-- reach such ids after a stale response is dropped. Wrap once per client and
-- keep live cancellations intact (both colon and dot call styles).
local function guard_completed_cancellation(client)
	local current = client.cancel_request
	if type(current) ~= "function" or type(client.requests) ~= "table" or cancel_guards[client] then
		return
	end
	cancel_guards[client] = true
	local original = current
	client.cancel_request = function(first, ...)
		local id = first == client and select(1, ...) or first
		if id ~= nil and client.requests[id] == nil then
			return false
		end
		if first == client then
			return original(first, ...)
		end
		return original(client, first, ...)
	end
end

-- Debounced custom autotrigger -------------------------------------------------

local function stop_auto_timer(buf)
	local timer = auto_timers[buf]
	if timer then
		auto_timers[buf] = nil
		timer:stop()
		timer:close()
	end
end

local function invalidate(buf)
	epochs[buf] = (epochs[buf] or 0) + 1
end

local function suppress(buf)
	stop_auto_timer(buf)
	invalidate(buf)
	suppressed[buf] = true
end

-- A request is only forwarded to the aggregator while its input context is
-- still current. Core already drops responses after a row/mode change, but not
-- after a same-row edit, comment transition or buffer switch, so those would
-- otherwise reopen a stale menu.
local function context_is_current(buf, win, changedtick, row, col, epoch)
	if not vim.api.nvim_buf_is_valid(buf) or not vim.api.nvim_win_is_valid(win) then
		return false
	end
	if
		vim.api.nvim_get_current_buf() ~= buf
		or vim.api.nvim_get_current_win() ~= win
		or vim.api.nvim_win_get_buf(win) ~= buf
		or vim.api.nvim_buf_get_changedtick(buf) ~= changedtick
		or (epochs[buf] or 0) ~= epoch
	then
		return false
	end
	local cursor = vim.api.nvim_win_get_cursor(win)
	return cursor[1] == row and cursor[2] == col and vim.api.nvim_get_mode().mode:match("^i") ~= nil
end

-- Issue vim.lsp.completion.get() while wrapping each client's request handler so
-- a stale response (cleared input, comment, buffer switch) is dropped instead of
-- being handed to core's aggregator.
local function get_guarded(buf, changedtick)
	local win = vim.api.nvim_get_current_win()
	local cursor = vim.api.nvim_win_get_cursor(win)
	local epoch = epochs[buf] or 0
	local originals = {}
	local ok, err = pcall(function()
		for _, client in ipairs(vim.lsp.get_clients({ bufnr = buf, method = "textDocument/completion" })) do
			local original = client.request
			originals[#originals + 1] = { client = client, request = original }
			client.request = function(self, method, params, handler, request_buf, ...)
				if method ~= "textDocument/completion" or type(handler) ~= "function" then
					return original(self, method, params, handler, request_buf, ...)
				end
				local target_buf = request_buf
				if target_buf == nil or target_buf == 0 then
					target_buf = vim.api.nvim_get_current_buf()
				end
				if target_buf ~= buf then
					return original(self, method, params, handler, request_buf, ...)
				end
				local guarded = function(err, result, context, ...)
					if not context_is_current(buf, win, changedtick, cursor[1], cursor[2], epoch) then
						return
					end
					return handler(err, result, context, ...)
				end
				return original(self, method, params, guarded, request_buf, ...)
			end
		end
		vim.lsp.completion.get()
	end)
	for _, entry in ipairs(originals) do
		entry.client.request = entry.request
	end
	if not ok then
		error(err, 0)
	end
end

-- The 0.13 API takes a { row, col } pair and returns CaptureInfo tables whose
-- `capture` field is the same string the old positional helper returned.
local function in_comment(buf, row, col)
	if col <= 0 then
		return false
	end
	local ok, captures = pcall(vim.treesitter.get_captures, buf, { row, col - 1 })
	if ok then
		for _, capture in ipairs(captures) do
			if capture.capture:lower():find("comment", 1, true) then
				return true
			end
		end
	end
	local syntax_group = vim.fn.synIDattr(vim.fn.synID(row + 1, col, 1), "name")
	return syntax_group:lower():find("comment", 1, true) ~= nil
end

local function allowed(buf)
	if not vim.api.nvim_buf_is_valid(buf) or not vim.api.nvim_buf_is_loaded(buf) then
		return false
	end
	if suppressed[buf] or vim.bo[buf].buftype ~= "" or vim.bo[buf].filetype == "bigfile" then
		return false
	end
	if vim.b[buf].completion == false or vim.g.completion == false or vim.fn.pumvisible() == 1 then
		return false
	end
	if #vim.lsp.get_clients({ bufnr = buf, method = "textDocument/completion" }) == 0 then
		return false
	end
	local cursor = vim.api.nvim_win_get_cursor(0)
	local line = vim.api.nvim_buf_get_lines(buf, cursor[1] - 1, cursor[1], false)[1] or ""
	local word = vim.fn.matchstr(line:sub(1, cursor[2]), [[\k*$]])
	return vim.fn.strchars(word) >= 2 and not in_comment(buf, cursor[1] - 1, cursor[2])
end

local function schedule_auto(buf)
	stop_auto_timer(buf)
	if vim.api.nvim_get_current_buf() ~= buf or not allowed(buf) then
		return
	end
	local changedtick = vim.api.nvim_buf_get_changedtick(buf)
	local timer = assert(vim.uv.new_timer())
	auto_timers[buf] = timer
	timer:start(
		auto_trigger_delay,
		0,
		vim.schedule_wrap(function()
			if auto_timers[buf] ~= timer then
				return
			end
			auto_timers[buf] = nil
			timer:close()
			if
				vim.api.nvim_get_current_buf() == buf
				and vim.api.nvim_buf_is_valid(buf)
				and vim.api.nvim_buf_get_changedtick(buf) == changedtick
				and vim.api.nvim_get_mode().mode:match("^i")
				and allowed(buf)
			then
				get_guarded(buf, changedtick)
			end
		end)
	)
end

function M.suppress(buf)
	stop_auto_timer(buf)
	invalidate(buf)
	suppressed[buf] = true
end

function M.reset(buf)
	suppressed[buf] = nil
	stop_auto_timer(buf)
	invalidate(buf)
end

function M.attach(client, bufnr)
	if client:supports_method("textDocument/completion", bufnr) then
		guard_completed_cancellation(client)
		local convert = require("mayon.features.completion").convert
		vim.lsp.completion.enable(true, client.id, bufnr, { autotrigger = true, convert = convert })
	end
end

function M.setup(opts)
	suppressed = {}
	epochs = {}
	while next(auto_timers) do
		stop_auto_timer(next(auto_timers))
	end
	local group = vim.api.nvim_create_augroup("MayonNativeCompletion", { clear = true })

	local function configure_cpp(buf)
		vim.bo[buf].completefunc = "v:lua.require'mayon.features.completion'.snippet_complete"
		local complete = vim.bo[buf].complete
		if not vim.tbl_contains(vim.split(complete, ",", { plain = true }), "F") then
			vim.bo[buf].complete = complete .. (complete == "" and "" or ",") .. "F"
		end
	end
	vim.api.nvim_create_autocmd("FileType", {
		group = group,
		pattern = "cpp",
		callback = function(ev)
			configure_cpp(ev.buf)
		end,
	})
	for _, buf in ipairs(vim.api.nvim_list_bufs()) do
		if vim.api.nvim_buf_is_loaded(buf) and vim.bo[buf].filetype == "cpp" then
			configure_cpp(buf)
		end
	end

	vim.api.nvim_create_autocmd("CompleteDone", { group = group, callback = opts.expand_snippet })
	vim.api.nvim_create_autocmd("TextChangedI", {
		group = group,
		callback = function(ev)
			invalidate(ev.buf)
			schedule_auto(ev.buf)
		end,
	})
	-- A menu closed with Esc stays suppressed until the next actual keystroke,
	-- so the menu's own rollback TextChangedI cannot retrigger a request.
	vim.api.nvim_create_autocmd("InsertCharPre", {
		group = group,
		callback = function(ev)
			suppressed[ev.buf] = nil
		end,
	})
	vim.api.nvim_create_autocmd("CursorMovedI", {
		group = group,
		callback = function(ev)
			invalidate(ev.buf)
		end,
	})
	vim.api.nvim_create_autocmd({ "InsertLeave", "BufLeave", "BufWipeout", "LspDetach" }, {
		group = group,
		callback = function(ev)
			stop_auto_timer(ev.buf)
			invalidate(ev.buf)
			suppressed[ev.buf] = nil
			if ev.event == "BufWipeout" then
				epochs[ev.buf] = nil
			end
		end,
	})
end

return M
