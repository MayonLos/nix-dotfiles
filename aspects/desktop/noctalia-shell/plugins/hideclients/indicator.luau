-- Restores the `hideclients` module the mangobar bar had: an eye-off glyph
-- plus the number of minimized windows, hidden while nothing is minimized.
--
-- Mango keeps minimized clients in its scratchpad pool and publishes the
-- per-monitor count as `hide_clients` over IPC. Instead of polling `mmsg get
-- all-monitors` once per second, this entry subscribes to `mmsg watch
-- all-monitors`: Mango pushes a full `{"monitors":[...]}` snapshot to every
-- watcher after each arrange pass, and arrange runs exactly when the count can
-- change (minimize, restore, scratchpad switch). The watch also receives an
-- initial snapshot on connect, so one long-lived process replaces 86,400
-- process spawns and JSON decodes per day while staying just as responsive.
--
-- Noctalia has no built-in counter widget; the built-in taskbar can show
-- per-window minimized badges instead, which is a different presentation.
--
-- @mmsg@, @sleep@ and @mutedFg@ are substituted at build time by the Home
-- Manager module: an absolute store path avoids depending on the service PATH,
-- and the muted token keeps the repository's One Dark palette authoritative.
local MMSG = "@mmsg@"
local SLEEP = "@sleep@"
local COLOR = "@mutedFg@"

-- Mango exports XDG_CURRENT_DESKTOP=mango. Other compositors have no
-- `hide_clients` IPC, so the widget stays hidden there instead of starting a
-- watch that could never connect.
local mangoSession = noctalia.getenv("XDG_CURRENT_DESKTOP") == "mango"
local count = 0
local watching = false

local function apply()
  if count <= 0 then
    barWidget.setVisible(false)
    return
  end
  barWidget.setGlyph("eye-off")
  barWidget.setText(tostring(count))
  barWidget.setTooltip({
    { key = "最小化窗口", value = tostring(count) },
    { key = "恢复最近一个", value = "点击" },
  })
  barWidget.setVisible(true)
end

-- Each line is one complete monitor snapshot. Mango drops the connection if a
-- watcher stops draining it, so a line can also arrive from a restarted watch:
-- parse independently and only repaint when the aggregate changed.
local function consume(line)
  local data = noctalia.json.decode(line)
  if type(data) ~= "table" or type(data.monitors) ~= "table" then
    return
  end
  local total = 0
  for _, monitor in ipairs(data.monitors) do
    total = total + (tonumber(monitor.hide_clients) or 0)
  end
  if total ~= count then
    count = total
    apply()
  end
end

local function startWatch()
  if not mangoSession or watching then
    return
  end
  -- The wrapper reconnects mmsg if the compositor drops the IPC connection
  -- while the session lives. A refused launch (per-plugin stream cap, worker
  -- failure) is retried by update() below.
  watching = noctalia.runStream(
    "while :; do " .. MMSG .. " watch all-monitors 2>/dev/null; " .. SLEEP .. " 2; done",
    consume
  )
end

-- The watch is event-driven, so update() is not a poll: it only retries a
-- stream the host refused to start. The 30 s interval keeps this widget's
-- update timer (Noctalia arms one for every scripted widget) out of the idle
-- path while still recovering within a minute.
function update()
  startWatch()
end

function onClick()
  if count > 0 then
    -- Same verb as the Mango keybind: show a client from the minimized pool.
    noctalia.runAsync(MMSG .. " dispatch toggle_scratchpad")
  end
end

function onExit()
  barWidget.setVisible(false)
end

barWidget.setColor(COLOR)
barWidget.setGlyphColor(COLOR)
barWidget.setVisible(false)
noctalia.setUpdateInterval(30000)
startWatch()
apply()
