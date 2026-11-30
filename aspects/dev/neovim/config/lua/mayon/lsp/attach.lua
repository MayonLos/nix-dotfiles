-- LspAttach: per-buffer behaviour gated by what the server actually supports.
-- Capability opt-ins are explicit so a server that omits a feature never gets
-- speculative requests (0.12 auto CodeLens is deliberately not requested).
local M = {}

function M.attach(event)
	local bufnr = event.buf
	local client = vim.lsp.get_client_by_id(event.data and event.data.client_id)
	if not client then
		return
	end
	require("mayon.lsp.keymaps").attach(bufnr)
	local function supports(method)
		return client:supports_method(method, bufnr)
	end
	if supports("textDocument/codeLens") then
		vim.lsp.codelens.enable(false, { bufnr = bufnr, client_id = client.id })
	end
	if supports("textDocument/linkedEditingRange") then
		vim.lsp.linked_editing_range.enable(true, { client_id = client.id })
	end
	if supports("textDocument/onTypeFormatting") then
		vim.lsp.on_type_formatting.enable(true, { client_id = client.id })
	end
	if supports("textDocument/documentColor") then
		vim.lsp.document_color.enable(true, { bufnr = bufnr, client_id = client.id })
	end
	if supports("textDocument/completion") then
		require("mayon.features.native_completion").attach(client, bufnr)
	end
end

return M
