-- Capability baseline shared by every server. Native capabilities are the
-- contract: no plugin-specific extension flags are added here.
local M = {}

function M.setup()
	vim.lsp.config("*", { capabilities = vim.lsp.protocol.make_client_capabilities() })
end

return M
