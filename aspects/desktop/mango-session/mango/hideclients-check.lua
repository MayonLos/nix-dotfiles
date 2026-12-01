-- Unit-test the generated hideclients Luau entry against mocked Noctalia host
-- globals. The running shell owns JSON decoding and the Mango IPC stream, so
-- this covers only the entry's own decisions: one watch stream at load, count
-- aggregation from stream snapshots, hiding at zero, the click gate, and
-- recovery when noctalia.runStream refuses to start the watch.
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
	streams = {},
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
elseif scenario == "refused_stream" then
	-- The host refuses the load-time launch, so update() is the only path that
	-- can start the watch.
	host.failLaunches = 1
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
	runStream = function(command, callback)
		state.streams[#state.streams + 1] = { command = command, callback = callback }
		if host.failLaunches > 0 then
			host.failLaunches = host.failLaunches - 1
			-- A refused launch never registers a line callback.
			state.streams[#state.streams].callback = nil
			return false
		end
		return true
	end,
	runAsync = function(command, callback)
		state.runs[#state.runs + 1] = command
		if callback ~= nil then
			state.callbacks[#state.callbacks + 1] = callback
		end
		return true
	end,
	json = {
		decode = function(raw)
			-- "not json" is the harness' sentinel for undecodable output; the
			-- mock otherwise returns whatever snapshot emit()/snapshot() queued.
			if host.decodeNil or raw == "not json" then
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

local function lastStream()
	return state.streams[#state.streams] or {}
end

local function lastRun()
	return state.runs[#state.runs] or ""
end

local function emit(line)
	local callback = lastStream().callback
	assert(callback ~= nil, "no active stream to feed")
	callback(line or "")
end

local function snapshot(monitors)
	host.monitors = monitors
	emit('{"monitors":[]}')
end

local function check(condition, message)
	assert(condition, scenario .. ": " .. message)
end

if scenario == "hides_at_zero" then
	check(state.interval == 30000, "watchdog interval must stay 30 s, got " .. tostring(state.interval))
	check(state.visible == false, "widget must start hidden")
	check(state.glyph == nil and state.text == nil, "hidden widget must not paint a count")
	check(state.color ~= nil and state.glyphColor ~= nil, "palette colors must be set once at load")
	check(#state.streams == 1, "load must open exactly one watch stream, got " .. tostring(#state.streams))
	local command = lastStream().command or ""
	check(command:find("watch all%-monitors") ~= nil, "stream must subscribe to all monitors, got " .. command)
	check(command:find("get all%-monitors") == nil, "the 1 s polling query must be gone, got " .. command)
	check(command:find("while :") ~= nil, "stream must reconnect if mmsg exits, got " .. command)
	check(#state.runs == 0, "load must not spawn a one-shot process")
	onExit()
	check(state.visible == false, "onExit must keep the widget hidden")
elseif scenario == "count" then
	host.monitors = { { hide_clients = 2 }, { hide_clients = 1 } }
	emit()
	check(state.visible == true, "a non-zero count must show the widget")
	check(state.text == "3", "per-monitor hide_clients must be summed, got " .. tostring(state.text))
	check(state.glyph == "eye-off", "widget glyph must stay eye-off")
	check(type(state.tooltip) == "table" and #state.tooltip == 2, "tooltip must carry count and action")

	local writes = state.textWrites
	snapshot({ { hide_clients = 2 }, { hide_clients = 1 } })
	check(state.textWrites == writes, "an unchanged count must not repaint the widget")

	snapshot({ {}, { hide_clients = "2" } })
	check(state.text == "2", "missing fields count as zero and numeric strings convert")

	snapshot({ { hide_clients = 0 } })
	check(state.visible == false, "zero minimized windows must hide the widget")

	-- A reconnect sends the full snapshot again; the aggregate must not
	-- drift if a stale stream also delivered an older count first.
	snapshot({ { hide_clients = 2 }, { hide_clients = 0 } })
	check(state.text == "2", "a new snapshot must replace, not add to, the old count")
elseif scenario == "malformed" then
	host.monitors = { { hide_clients = 1 } }
	emit()
	check(state.text == "1", "the first snapshot must apply")

	host.decodeNil = true
	snapshot({ { hide_clients = 9 } })
	check(state.text == "1", "undecodable output must keep the last good count")

	host.decodeNil = false
	local callback = lastStream().callback
	callback("not json")
	check(state.text == "1", "a non-object line must keep the last good count")
elseif scenario == "refused_stream" then
	check(#state.streams == 1, "load must try the watch once")
	check(#state.runs == 0, "a refused watch must not fall back to spawning a poll")
	-- A refused runStream never calls back; update() is the recovery path.
	update()
	check(#state.streams == 2, "update() must retry a refused watch")
	host.monitors = { { hide_clients = 4 } }
	emit()
	check(state.text == "4", "counter must update after the retried watch starts")
elseif scenario == "click_gate" then
	onClick()
	check(#state.runs == 0, "a click with no minimized windows must do nothing")

	host.monitors = { { hide_clients = 1 } }
	emit()
	check(state.text == "1", "count must be applied before the click")
	local before = #state.runs
	onClick()
	check(#state.runs == before + 1, "a click with a minimized window must dispatch a restore")
	check(lastRun():find("toggle_scratchpad") ~= nil, "click must use toggle_scratchpad, got " .. lastRun())
	check(#state.callbacks == 0, "the restore dispatch must not wait for output")
elseif scenario == "non_mango" then
	check(#state.streams == 0, "must not open a Mango watch outside a Mango session")
	update()
	check(#state.streams == 0, "update() must not start a watch outside a Mango session")
	check(state.visible == false, "widget must be hidden outside a Mango session")
else
	error("unknown scenario: " .. scenario)
end

print("hideclients-plugin: PASS " .. scenario)
