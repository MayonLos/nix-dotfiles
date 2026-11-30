local function on_attach(client)
	-- Ruff owns lint diagnostics and import actions; basedpyright owns types.
	-- Remove only Ruff's overlapping navigation/documentation handlers.
	client.server_capabilities.hoverProvider = false
	client.server_capabilities.definitionProvider = false
end

return {
	config = {
		on_attach = on_attach,
		init_options = {
			settings = {
				lineLength = 100,
				-- basedpyright owns undefined-name/type diagnostics (F821).
				lint = { enable = true, ignore = { "F821" } },
			},
		},
	},
}
