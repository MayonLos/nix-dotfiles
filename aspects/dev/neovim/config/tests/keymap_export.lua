-- Keymap snapshot + documentation coverage.
--
-- The snapshot fixture (`tests/fixtures/keymaps.json`) is the regression gate:
-- any added, removed or re-described global mapping must be an explicit fixture
-- change, so the diff is the change list. Leader tokens used in docs/keymap.md
-- are then resolved against the same snapshot so the canonical document cannot
-- mention a mapping that does not exist.
local modes = { "n", "x", "o", "v", "i", "t" }
local entries = {}
for _, mode in ipairs(modes) do
	for _, mapping in ipairs(vim.api.nvim_get_keymap(mode)) do
		entries[#entries + 1] = {
			mode = mode,
			lhs = mapping.lhs,
			desc = mapping.desc or "",
		}
	end
end
table.sort(entries, function(left, right)
	if left.mode == right.mode then
		return left.lhs < right.lhs
	end
	return left.mode < right.mode
end)

local function key(entry)
	return entry.mode .. "\0" .. entry.lhs
end

local export_path = vim.env.NVIM_KEYMAP_EXPORT
if export_path and export_path ~= "" then
	local file = assert(io.open(export_path, "w"))
	file:write(vim.json.encode(entries))
	file:close()
end

local fixture_path = vim.env.NVIM_KEYMAP_FIXTURE
if fixture_path and fixture_path ~= "" then
	local file = assert(io.open(fixture_path, "r"))
	local fixture = vim.json.decode(file:read("*a"))
	file:close()
	local expected = {}
	for _, entry in ipairs(fixture) do
		expected[key(entry)] = entry.desc
	end
	local actual = {}
	for _, entry in ipairs(entries) do
		actual[key(entry)] = entry.desc
	end
	local added, removed, changed = {}, {}, {}
	for k, desc in pairs(actual) do
		if expected[k] == nil then
			added[#added + 1] = k:gsub("%z", " → ")
		elseif expected[k] ~= desc then
			changed[#changed + 1] = k:gsub("%z", " → ") .. ": " .. expected[k] .. " -> " .. desc
		end
	end
	for k in pairs(expected) do
		if actual[k] == nil then
			removed[#removed + 1] = k:gsub("%z", " → ")
		end
	end
	table.sort(added)
	table.sort(removed)
	table.sort(changed)
	assert(#added == 0, "keymap snapshot: added mappings: " .. table.concat(added, ", "))
	assert(#removed == 0, "keymap snapshot: removed mappings: " .. table.concat(removed, ", "))
	assert(#changed == 0, "keymap snapshot: changed descriptions: " .. table.concat(changed, "; "))
end

-- Documentation coverage: every `␣token` in docs/keymap.md must resolve to a
-- real mapping or to a prefix group. Slash continuations (␣mn/mN) are resolved
-- as leader + segment, matching how the table is written.
-- Mappings that are registered after startup by lazy plugin setup. The docs
-- coverage check still verifies them by owner instead of silently skipping:
-- each one must be absent from the startup snapshot (otherwise the owner moved
-- and the allowlist needs an update) and must be documented here.
local deferred = {
	[" uL"] = "mayon.lsp.keymaps setup on the first document with a language server",
	[" ch"] = "mayon.lsp.keymaps setup on the first document with a language server",
	[" ll"] = "mayon.lsp.diagnostics setup on the first document with a language server",
	[" lr"] = "mayon.lsp.keymaps setup on the first document with a language server",
	[" mx"] = "multicursor.nvim active keymap layer (only while cursors exist)",
}

local docs_path = vim.env.NVIM_KEYMAP_DOCS
if docs_path and docs_path ~= "" then
	local by_lhs = {}
	for _, entry in ipairs(entries) do
		by_lhs[entry.lhs] = true
	end
	for lhs in pairs(deferred) do
		assert(not by_lhs[lhs], "deferred keymap is now registered at startup: " .. lhs)
	end
	local prefixes = {}
	for lhs in pairs(by_lhs) do
		for index = 1, #lhs - 1 do
			prefixes[lhs:sub(1, index)] = true
		end
	end
	local unresolved = {}
	local checked = {}
	local line_number = 0
	for _, line in ipairs(vim.fn.readfile(docs_path)) do
		line_number = line_number + 1
		local search_from = 1
		while true do
			local start = line:find("␣", search_from, true)
			if not start then
				break
			end
			local suffix = line:sub(start + #"␣"):match("^([A-Za-z0-9?%.,;]+)")
			if suffix then
				local segments = { suffix }
				local rest = line:sub(start + #"␣" + #suffix)
				for segment in rest:gmatch("^/([A-Za-z0-9?%.,;]+)") do
					segments[#segments + 1] = segment
					rest = rest:sub(#segment + 2)
				end
				for segment_index, segment in ipairs(segments) do
					local lhs = " " .. segment
					local candidate = segment_index > 1 and by_lhs[lhs] or by_lhs[lhs]
					if not candidate and not prefixes[lhs] and not deferred[lhs] then
						unresolved[#unresolved + 1] = ("%d:%s"):format(line_number, lhs)
					end
					checked[lhs] = true
				end
				search_from = start + #"␣"
			else
				search_from = start + #"␣"
			end
		end
	end
	assert(#unresolved == 0, "docs/keymap.md mentions missing leader mappings: " .. table.concat(unresolved, ", "))
	print(
		("keymap export: %d mappings, %d documented leader tokens, %d deferred owners"):format(
			#entries,
			vim.tbl_count(checked),
			vim.tbl_count(deferred)
		)
	)
end

print(("Keymap snapshot checks passed: %d mappings"):format(#entries))
