-- AI status: the provider/busy snapshot behind the statusline AI section and the
-- CodeCompanion request bookkeeping. Cached provider walks are invalidated by
-- events, never recomputed on every redraw.
local M = {}

local codecompanion_requests = {}
local copilot_pending_cache = nil
local diag_cache = { errors = 0, warnings = 0 }

local function invalidate_copilot_pending()
	copilot_pending_cache = nil
end

local function copilot_pending()
	if copilot_pending_cache ~= nil then
		return copilot_pending_cache
	end
	local pending = 0
	for _, client in ipairs(vim.lsp.get_clients({ name = "copilot" })) do
		for _, request in pairs(client.requests or {}) do
			if request.type == "pending" and request.method == "textDocument/inlineCompletion" then
				pending = pending + 1
			end
		end
	end
	copilot_pending_cache = pending
	return pending
end

local function ai_status()
	local completion = package.loaded["mayon.features.ai_completion"]
	local provider = completion and completion.provider or "copilot"
	local pending = completion and completion.pending or 0
	local requests = 0
	for _ in pairs(codecompanion_requests) do
		requests = requests + 1
	end
	local companion_loaded = package.loaded.codecompanion ~= nil
	local companion_command = vim.fn.exists(":CodeCompanion") == 2
	local copilot_pending_n = provider == "copilot" and copilot_pending() or 0
	local completion_pending = provider == "deepseek" and pending or provider == "copilot" and copilot_pending_n or 0
	return {
		provider = provider,
		completion_enabled = provider ~= "off",
		completion_generating = provider ~= "off"
			and ((completion and completion.busy == true) or completion_pending > 0),
		completion_pending = completion_pending,
		codecompanion_enabled = companion_loaded or companion_command,
		codecompanion_generating = requests > 0,
		codecompanion_requests = requests,
	}
end

function M.status()
	return ai_status()
end

-- Invalidate the cached Copilot request walk (LSP events or request changes).
function M.invalidate()
	invalidate_copilot_pending()
end

-- Track overlapping CodeCompanion requests by request id (User autocmd data).
function M.track(args)
	local data = args.data or {}
	local id = data.id
	if args.match == "CodeCompanionRequestStarted" and id ~= nil and not codecompanion_requests[id] then
		local adapter = data.adapter
		codecompanion_requests[id] = adapter and (adapter.formatted_name or adapter.name) or "CodeCompanion"
	elseif args.match == "CodeCompanionRequestFinished" and id ~= nil then
		codecompanion_requests[id] = nil
	end
end

return M
