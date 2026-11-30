return {
	config = {
		-- Keep YAML language support local: schema store lookups are network
		-- requests the editor must not make.
		settings = { yaml = { schemaStore = { enable = false } } },
	},
}
