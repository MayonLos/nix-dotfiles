local function diagnostics(err, result, ctx, config)
	for _, diagnostic in ipairs(result and result.diagnostics or {}) do
		if tostring(diagnostic.code) == "2" then
			diagnostic.severity = vim.lsp.protocol.DiagnosticSeverity.Hint
		end
	end
	return vim.lsp.handlers["textDocument/publishDiagnostics"](err, result, ctx, config)
end

return {
	config = {
		handlers = { ["textDocument/publishDiagnostics"] = diagnostics },
	},
}
