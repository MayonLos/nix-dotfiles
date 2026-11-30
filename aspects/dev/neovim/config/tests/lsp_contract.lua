-- P3 LSP contract: enabled config inventory, native default-key audit and a
-- headless `:checkhealth vim.lsp` pass. The audit is explicit instead of
-- relying on manual checks: every 0.11/0.12 native LSP default (`gra`, `grn`,
-- `grr`, `gri`, `grt`, `grx`, `gO`, insert-mode CTRL-S) must either stay the
-- native global mapping or be a documented buffer-local override.
local lsp = require("mayon.lsp")
lsp.setup()

local generated = require("mayon.generated.languages").servers
local generated_count = vim.tbl_count(generated)

-- Enabled configs are exactly the generated contract: nvim-lspconfig may ship
-- many more config files, so only enabled entries are compared.
-- Copilot's inline-completion client is declared by the AI feature, not by the
-- language contribution; it is the one expected extra enabled config.
local enabled_configs = vim.lsp.get_configs({ enabled = true })
local enabled_names = {}
for _, config in ipairs(enabled_configs) do
	local name = config.name
	assert(type(name) == "string", "enabled LSP config without a name")
	enabled_names[#enabled_names + 1] = name
	if name ~= "copilot" then
		assert(generated[name], "enabled LSP config is missing from generated languages: " .. name)
	end
end
table.sort(enabled_names)
local expected_enabled = generated_count + (vim.lsp.is_enabled("copilot") and 1 or 0)
assert(
	#enabled_configs == expected_enabled,
	("enabled LSP config count %d does not match expected %d (generated servers plus copilot)"):format(
		#enabled_configs,
		expected_enabled
	)
)
for name in pairs(generated) do
	assert(vim.lsp.is_enabled(name), "generated LSP server is not enabled: " .. name)
end

-- Native default globals. `desc` is the exact string from
-- vim/_core/defaults.lua; `decision` records whether this config keeps the
-- native owner or deliberately replaces it. A kept mapping whose desc changed
-- means the config silently shadowed a default.
local native_defaults = {
	{ lhs = "gra", modes = { "n", "x" }, desc = "vim.lsp.buf.code_action()", decision = "retain" },
	{ lhs = "grn", modes = { "n" }, desc = "vim.lsp.buf.rename()", decision = "retain" },
	{ lhs = "grr", modes = { "n" }, desc = "vim.lsp.buf.references()", decision = "retain" },
	{ lhs = "gri", modes = { "n" }, desc = "vim.lsp.buf.implementation()", decision = "retain" },
	{ lhs = "grt", modes = { "n" }, desc = "vim.lsp.buf.type_definition()", decision = "retain" },
	{ lhs = "grx", modes = { "n" }, desc = "vim.lsp.codelens.run()", decision = "retain" },
	{ lhs = "gO", modes = { "n" }, desc = "vim.lsp.buf.document_symbol()", decision = "retain" },
	{
		lhs = "<C-S>",
		modes = { "i" },
		desc = "Save Buffer",
		decision = "override",
		reason = "insert CTRL-S is the save contract; signature help stays on gK",
	},
	{ lhs = "<C-S>", modes = { "s" }, desc = "vim.lsp.buf.signature_help()", decision = "retain" },
}

local audit = {}
for _, default in ipairs(native_defaults) do
	for _, mode in ipairs(default.modes) do
		local mapping = vim.fn.maparg(default.lhs, mode, false, true)
		assert(
			mapping ~= nil and mapping.lhs ~= nil,
			("native LSP default is missing: %s (%s)"):format(default.lhs, mode)
		)
		if default.decision == "retain" then
			assert(
				mapping.desc == default.desc,
				("native LSP default was silently overridden: %s (%s) -> %s"):format(
					default.lhs,
					mode,
					tostring(mapping.desc)
				)
			)
		else
			assert(
				mapping.desc == default.desc,
				("documented LSP override changed: %s (%s) -> %s"):format(default.lhs, mode, tostring(mapping.desc))
			)
		end
		audit[#audit + 1] = {
			lhs = default.lhs,
			mode = mode,
			decision = default.decision,
			desc = mapping.desc,
			reason = default.reason,
		}
	end
end

-- Documented buffer-local overrides created on attach. They must not shadow the
-- same action globally: the native mapping remains the single global owner.
local buffer_overrides = {
	{ lhs = "grr", desc = "Find References Preview" },
	{ lhs = "grx", desc = "Run Code Lens" },
	{ lhs = "K", desc = "Show Hover Documentation" },
	{ lhs = "gd", desc = "Jump to Definition" },
	{ lhs = "gK", desc = "Show Signature Help" },
}
local audit_buf = vim.api.nvim_create_buf(false, true)
require("mayon.lsp.keymaps").attach(audit_buf)
local buffer_maps = {}
for _, keymap in ipairs(vim.api.nvim_buf_get_keymap(audit_buf, "n")) do
	buffer_maps[keymap.lhs] = keymap.desc
end
local attached = {}
for _, override in ipairs(buffer_overrides) do
	assert(buffer_maps[override.lhs] == override.desc, "missing LspAttach map: " .. override.lhs)
	attached[#attached + 1] = { lhs = override.lhs, desc = override.desc }
end
vim.api.nvim_buf_delete(audit_buf, { force = true })

-- Re-read the effective maps after keymaps.setup(): the retain/override audit
-- above already ran after lsp.setup(), so this only guards later shadowing.
for _, default in ipairs(native_defaults) do
	local mapping = vim.fn.maparg(default.lhs, default.modes[1], false, true)
	assert(mapping.desc == default.desc, "global LSP map changed: " .. default.lhs)
end

-- Headless `:checkhealth vim.lsp`: only accept exact environment warnings.
-- These two language servers come from the host PATH (the build sandbox has
-- neither), so the health report explains them; in a desktop install they are
-- executable and produce no warning. Every other line fails the check.
local health_whitelist = {
	"'docker-langserver' is not executable",
	"'matlab-ls' is not executable",
}
vim.cmd("checkhealth vim.lsp")
vim.wait(1000)
local health_lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
local health_issues = {}
local health_enabled = {}
local in_enabled = false
for _, line in ipairs(health_lines) do
	if line:find("vim.lsp: Enabled Configurations", 1, true) then
		in_enabled = true
	elseif in_enabled then
		local name = line:match("^%s*%- ([%w_]+):%s*$")
		if name then
			health_enabled[#health_enabled + 1] = name
		elseif line:match("^%S") and not line:match("^%-") then
			-- The next section starts at column zero; configuration entries are
			-- always list items, so a non-list line ends the section.
			in_enabled = false
		end
	end
	if line:find("❌ ERROR", 1, true) or line:find("⚠️ WARNING", 1, true) then
		local accepted = false
		for _, pattern in ipairs(health_whitelist) do
			if line:find(pattern, 1, true) then
				accepted = true
				break
			end
		end
		if not accepted then
			health_issues[#health_issues + 1] = line
		end
	end
end
assert(#health_issues == 0, "checkhealth vim.lsp reported issues: " .. vim.inspect(health_issues))
assert(
	#health_enabled == expected_enabled,
	("checkhealth lists %d enabled LSP configs, expected %d"):format(#health_enabled, expected_enabled)
)

local report = {
	generated = generated_count,
	enabled = enabled_names,
	health_enabled = health_enabled,
	native = audit,
	buffer_overrides = attached,
	health_issues = health_issues,
}
if vim.env.NVIM_LSP_AUDIT_REPORT and vim.env.NVIM_LSP_AUDIT_REPORT ~= "" then
	local file = assert(io.open(vim.env.NVIM_LSP_AUDIT_REPORT, "w"))
	file:write(vim.json.encode(report))
	file:close()
end
print(("LSP contract checks passed: %d servers, %d native defaults"):format(#enabled_configs, #audit))
