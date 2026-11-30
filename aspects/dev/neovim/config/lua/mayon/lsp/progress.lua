-- Native ui.progress_status only collects Progress events; LSP emits LspProgress.
-- Bridge once, keep a flat table of live tokens for LspDetach cleanup.
local M = {}

local active_progress = {}

local function progress_id(client_id, token)
	return ("lsp:%s:%s:%s"):format(client_id, type(token), tostring(token))
end

local function publish(id, client_id, value, status)
	local client = vim.lsp.get_client_by_id(client_id)
	local title = value.title or (client and client.name) or "LSP"
	local text = value.message or title
	local percent =
		math.max(0, math.min(100, math.floor(tonumber(value.percentage) or (status == "success" and 100 or 0))))
	if status == "running" then
		active_progress[id] = client_id
	else
		active_progress[id] = nil
	end
	vim.api.nvim_exec_autocmds("Progress", {
		pattern = "lsp",
		data = {
			id = id,
			title = tostring(title),
			text = tostring(text),
			source = "lsp",
			status = status,
			percent = percent,
			data = { client_id = client_id },
		},
	})
end

function M.setup()
	vim.ui.progress_status() -- Also initialize when --clean callers skip the statusline.
	local group = vim.api.nvim_create_augroup("NativeLspProgressBridge", { clear = true })
	vim.api.nvim_create_autocmd("LspProgress", {
		group = group,
		callback = function(event)
			local data = event.data or {}
			local client_id = data.client_id
			local params = data.params or {}
			local value = params.value
			local token = params.token
			if client_id == nil or token == nil or type(value) ~= "table" then
				return
			end
			local status = (value.kind == "begin" or value.kind == "report") and "running"
				or value.kind == "end" and "success"
			if not status then
				return
			end
			publish(progress_id(client_id, token), client_id, value, status)
		end,
	})
	vim.api.nvim_create_autocmd("LspDetach", {
		group = group,
		callback = function(event)
			local client_id = (event.data or {}).client_id
			if client_id == nil then
				return
			end
			vim.schedule(function()
				local client = vim.lsp.get_client_by_id(client_id)
				if client and next(client.attached_buffers or {}) then
					return
				end
				for id, owner in pairs(active_progress) do
					if owner == client_id then
						publish(id, client_id, { message = "" }, "cancel")
					end
				end
			end)
		end,
	})
end

return M
