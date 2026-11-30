-- Unit-test the generated hideclients Luau entry against mocked Noctalia host
-- globals. The running shell owns JSON decoding and Mango IPC, so this covers
-- only the entry's own decisions: count aggregation, hiding at zero, the click
-- gate, and recovery when noctalia.runAsync refuses to start a poll (the real
-- host then drops the callback reference and never calls it).
--
-- Usage: lua hideclients-check.lua <indicator.luau> <scenario>

local entry = assert(arg[1], "usage: hideclients-check.lua <indicator.luau> <scenario>")
local scenario = assert(arg[2], "missing scenario")

-- Everything the generated entry draws or starts, in observable form.
local state = {
	visible = nil,
	glyph = nil,
	text = nil,
	tooltip = nil,
	interval = nil,
	color = nil,
	glyphColor = nil,
	runs = {},
	callbacks = {},
	textWrites = 0,
}

barWidget = {
	setVisible = function(value)
		state.visible = value
	end,
	setGlyph = function(value)
		state.glyph = value
	end,
	setText = function(value)
		state.text = value
		state.textWrites = state.textWrites + 1
	end,
	setTooltip = function(value)
		state.tooltip = value
	end,
	setColor = function(value)
		state.color = value
	end,
	setGlyphColor = function(value)
		state.glyphColor = value
	end,
}

-- Scenario knobs read by the noctalia mock below. `non_mango` has to be set
-- before the entry is loaded because the session check runs at load time.
local host = {
	desktop = "mango",
	failLaunches = 0,
	monitors = {},
	decodeNil = false,
}

if scenario == "non_mango" then
	host.desktop = "sway"
end

noctalia = {
	getenv = function(name)
		if name == "XDG_CURRENT_DESKTOP" then
			return host.desktop
		end
		return nil
	end,
	setUpdateInterval = function(ms)
		state.interval = ms
	end,
	log = function() end,
	runAsync = function(command, callback)
		state.runs[#state.runs + 1] = command
		if host.failLaunches > 0 then
			host.failLaunches = host.failLaunches - 1
			-- The real host unrefs the callback and returns false, so it never runs.
			return false
		end
		if callback ~= nil then
			state.callbacks[#state.callbacks + 1] = callback
		end
		return true
	end,
	json = {
		decode = function(_)
			if host.decodeNil then
				return nil
			end
			return { monitors = host.monitors }
		end,
	},
}

local loaded, loadError = loadfile(entry)
assert(loaded, "cannot load plugin entry: " .. tostring(loadError))
loaded, loadError = pcall(loaded)
assert(loaded, "plugin entry raised while loading: " .. tostring(loadError))

local function lastRun()
	return state.runs[#state.runs] or ""
end

local function completePoll(result)
	local callback = table.remove(state.callbacks)
	assert(callback ~= nil, "no pending poll to complete")
	callback(result or { exitCode = 0, stdout = "{}", timedOut = false })
end

local function pollClean()
	local before = #state.runs
	update()
	assert(#state.runs == before + 1, "update() did not start a poll")
	completePoll()
end

local function check(condition, message)
	assert(condition, scenario .. ": " .. message)
end

if scenario == "hides_at_zero" then
	check(state.interval == 1000, "poll interval must stay at 1 s, got " .. tostring(state.interval))
	check(state.visible == false, "widget must start hidden")
	check(state.glyph == nil and state.text == nil, "hidden widget must not paint a count")
	check(state.color ~= nil and state.glyphColor ~= nil, "palette colors must be set once at load")
	onExit()
	check(state.visible == false, "onExit must keep the widget hidden")
elseif scenario == "count" then
	host.monitors = { { hide_clients = 2 }, { hide_clients = 1 } }
	update()
	check(#state.runs == 1, "first update must start exactly one poll")
	check(lastRun():find("get all%-monitors") ~= nil, "poll must read all monitors, got " .. lastRun())
	completePoll()
	check(state.visible == true, "a non-zero count must show the widget")
	check(state.text == "3", "per-monitor hide_clients must be summed, got " .. tostring(state.text))
	check(state.glyph == "eye-off", "widget glyph must stay eye-off")
	check(type(state.tooltip) == "table" and #state.tooltip == 2, "tooltip must carry count and action")

	local writes = state.textWrites
	pollClean()
	check(state.textWrites == writes, "an unchanged count must not repaint the widget")

	host.monitors = { {}, { hide_clients = "2" } }
	pollClean()
	check(state.text == "2", "missing fields count as zero and numeric strings convert")

	host.monitors = { { hide_clients = 0 } }
	pollClean()
	check(state.visible == false, "zero minimized windows must hide the widget")
elseif scenario == "click_gate" then
	onClick()
	check(#state.runs == 0, "a click with no minimized windows must do nothing")

	host.monitors = { { hide_clients = 1 } }
	pollClean()
	check(state.text == "1", "count must be applied before the click")
	local before = #state.runs
	onClick()
	check(#state.runs == before + 1, "a click with a minimized window must dispatch a restore")
	check(lastRun():find("toggle_scratchpad") ~= nil, "click must use toggle_scratchpad, got " .. lastRun())
elseif scenario == "busy_recovery" then
	host.failLaunches = 1
	update()
	check(#state.runs == 1, "first poll must be attempted")
	check(#state.callbacks == 0, "a refused launch must not queue a callback")
	-- A refused runAsync never calls back; the guard must still be cleared or the
	-- widget would stay frozen on the last count forever.
	update()
	check(#state.runs == 2, "a refused poll must not freeze the counter")
	host.monitors = { { hide_clients = 4 } }
	completePoll()
	check(state.text == "4", "counter must update after recovering from a refused poll")
elseif scenario == "poll_error" then
	update()
	completePoll({ exitCode = 1, stdout = "boom", timedOut = false })
	check(state.visible == false, "a failed poll must leave the widget unchanged")
	update()
	check(#state.runs == 2, "the busy guard must clear on a failed poll too")
	completePoll()
elseif scenario == "decode_failure" then
	host.decodeNil = true
	update()
	completePoll({ exitCode = 0, stdout = "not json", timedOut = false })
	check(state.visible == false, "undecodable IPC output must be ignored")
	-- Non-string stdout is rejected before decoding.
	update()
	completePoll({ exitCode = 0, stdout = nil, timedOut = false })
	check(state.visible == false, "missing stdout must be ignored")
elseif scenario == "non_mango" then
	check(state.visible == false, "widget must be hidden outside a Mango session")
	update()
	check(#state.runs == 0, "must not poll Mango IPC outside a Mango session")
else
	error("unknown scenario: " .. scenario)
end

print("hideclients-plugin: PASS " .. scenario)
