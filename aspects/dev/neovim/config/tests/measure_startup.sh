#!/usr/bin/env bash
# Startup-budget protocol shared by the neovim-startup-budget check and manual
# runs. Every sample starts a fresh HOME/XDG tree and a private working
# directory: reusing state would measure a warm cache instead of a cold start,
# and comparing numbers measured any other way is invalid. The median is
# reported so one host hiccup cannot decide the budget.
#
# This is measurement evidence only: a passing median says nothing about a real
# terminal, UI capability or hardware behavior.
set -euo pipefail

usage() {
	cat <<'EOF'
Usage: measure_startup.sh --nvim PATH [options]

  --nvim PATH        Neovim wrapper to measure (required)
  --runs N           Samples per scenario (default 5)
  --scenario LIST    Comma-separated scenarios (default empty,txt,lua):
                       empty  startup with no file argument
                       txt    startup with a first plain-text document
                       lua    startup with a first Lua document
                       none   -u NONE baseline (recorded, never thresholded)
  --threshold LIST   scenario=ms pairs, e.g. empty=30,txt=120,lua=140.
                     Exceeding a threshold exits nonzero after printing the
                     actual median.
  --json PATH        Write the complete report as JSON to PATH.
  -h, --help         Print this help.

Each scenario runs --runs fresh samples; the reported number is the median of
the "--- NVIM STARTED ---" line from --startuptime, in milliseconds.
EOF
}

die() {
	printf 'measure_startup: %s\n' "$*" >&2
	exit 2
}

nvim=""
runs=5
scenarios="empty,txt,lua"
json_path=""
thresholds=""

while [ "$#" -gt 0 ]; do
	case "$1" in
	--nvim)
		[ "$#" -ge 2 ] || die "--nvim needs a path"
		nvim=$2
		shift 2
		;;
	--runs)
		[ "$#" -ge 2 ] || die "--runs needs a number"
		runs=$2
		shift 2
		;;
	--scenario)
		[ "$#" -ge 2 ] || die "--scenario needs a list"
		scenarios=$2
		shift 2
		;;
	--threshold)
		[ "$#" -ge 2 ] || die "--threshold needs a list"
		thresholds=$2
		shift 2
		;;
	--json)
		[ "$#" -ge 2 ] || die "--json needs a path"
		json_path=$2
		shift 2
		;;
	-h | --help)
		usage
		exit 0
		;;
	*)
		die "unknown argument: $1 (try --help)"
		;;
	esac
done

[ -n "$nvim" ] || die "--nvim is required"
[ -x "$nvim" ] || die "not executable: $nvim"
case "$runs" in
'' | *[!0-9]*) die "--runs must be a positive integer" ;;
esac
[ "$runs" -ge 1 ] || die "--runs must be a positive integer"
"$nvim" --version >/dev/null 2>&1 || die "cannot run: $nvim"

IFS=',' read -r -a scenario_list <<<"$scenarios"
[ "${#scenario_list[@]}" -ge 1 ] || die "--scenario is empty"

# scenario_name=threshold_ms; absence means "record only".
declare -A threshold_ms=()
if [ -n "$thresholds" ]; then
	IFS=',' read -r -a pair_list <<<"$thresholds"
	for pair in "${pair_list[@]}"; do
		name=${pair%%=*}
		value=${pair#*=}
		[ "$name" != "$pair" ] || die "bad threshold: $pair"
		case "$value" in
		'' | *[!0-9]*) die "bad threshold value: $pair" ;;
		esac
		threshold_ms[$name]=$value
	done
fi

# Parse "013.291" (startuptime first field, cumulative ms) into integer
# microseconds so the median needs no floating point math.
parse_us() {
	local raw=$1 int frac
	int=${raw%%.*}
	frac=""
	if [ "$raw" != "$int" ]; then
		frac=${raw#*.}
	fi
	int=$((10#$int))
	frac="${frac}000"
	frac=$((10#${frac:0:3}))
	printf '%d\n' $((int * 1000 + frac))
}

format_ms() {
	printf '%d.%03d' $(($1 / 1000)) $(($1 % 1000))
}

work=$(mktemp -d "${TMPDIR:-/tmp}/nvim-startup.XXXXXX")
trap 'rm -rf "$work"' EXIT

# The wrapper supplies VIMINIT/NVIM_CONFIG_DIR; clear harness variables so a
# caller cannot accidentally measure a different startup path.
unset VIMINIT NVIM_TEST_FILE NVIM_STARTUP_CASE NVIM_SAMPLE
unset NVIM_LSP_INTEGRATION NVIM_HEALTH_REPORT NVIM_MANIFEST_COVERAGE
unset NVIM_APPNAME NVIM_SELFCHECK_REPORT NVIM_SELFCHECK_ACTIONS_DIR
# Keep the pack/config search path identical to a clean build sandbox; profile
# data dirs from the caller's shell must not add start payloads to the sample.
export XDG_DATA_DIRS=/nonexistent-nvim-startup-data-dirs
export XDG_CONFIG_DIRS=/nonexistent-nvim-startup-config-dirs

sample() {
	local scenario=$1 index=$2 root log arg line total
	local -a args=()
	root="$work/$scenario/$index"
	mkdir -p "$root/home" "$root/config" "$root/data" "$root/state" "$root/cache" "$root/project"
	log="$root/startuptime.log"

	case "$scenario" in
	empty)
		args=(--headless)
		;;
	txt)
		printf 'plain text fixture\n' >"$root/project/fixture.txt"
		args=(--headless fixture.txt)
		;;
	lua)
		printf 'local value = 1\nreturn value\n' >"$root/project/fixture.lua"
		args=(--headless fixture.lua)
		;;
	none)
		args=(-u NONE -i NONE -n --headless)
		;;
	*)
		die "unknown scenario: $scenario"
		;;
	esac

	(
		cd "$root/project" || exit 1
		HOME="$root/home" \
			XDG_CONFIG_HOME="$root/config" \
			XDG_DATA_HOME="$root/data" \
			XDG_STATE_HOME="$root/state" \
			XDG_CACHE_HOME="$root/cache" \
			"$nvim" "${args[@]}" --startuptime "$log" +qa >/dev/null 2>&1
	) || die "startup failed for scenario $scenario (sample $index)"

	total=""
	while IFS= read -r line; do
		case "$line" in
		*"--- NVIM STARTED ---"*)
			total=${line%%[[:space:]]*}
			break
			;;
		esac
	done <"$log"
	[ -n "$total" ] || die "no NVIM STARTED line for scenario $scenario (sample $index)"
	parse_us "$total"
}

# Print the median of the integer-microsecond arguments, sorted ascending.
median_us() {
	local values middle count
	mapfile -t values < <(printf '%s\n' "$@" | sort -n)
	count=${#values[@]}
	middle=$((count / 2))
	if [ $((count % 2)) -eq 1 ]; then
		printf '%d\n' "${values[$middle]}"
	else
		printf '%d\n' $(((${values[$middle - 1]} + ${values[$middle]}) / 2))
	fi
}

json_escape() {
	local value=$1
	value=${value//\\/\\\\}
	value=${value//\"/\\\"}
	printf '%s' "$value"
}

declare -A median_ms=()
declare -A samples_ms=()
declare -A passed=()
status=0

for scenario in "${scenario_list[@]}"; do
	case "$scenario" in
	empty | txt | lua | none) ;;
	*) die "unknown scenario: $scenario" ;;
	esac
	local_samples_us=()
	for ((index = 1; index <= runs; index++)); do
		local_samples_us+=("$(sample "$scenario" "$index")")
	done
	# Human-readable samples with three decimals, reused in the JSON report.
	samples=""
	for sample_us in "${local_samples_us[@]}"; do
		samples="${samples:+$samples, }$(format_ms "$sample_us")"
	done
	samples_ms[$scenario]=$samples
	median_us_value=$(median_us "${local_samples_us[@]}")
	median_ms[$scenario]=$(format_ms "$median_us_value")

	verdict="recorded"
	if [ "$scenario" = "none" ]; then
		verdict="baseline"
	elif [ -n "${threshold_ms[$scenario]:-}" ]; then
		if [ "$median_us_value" -le $((${threshold_ms[$scenario]} * 1000)) ]; then
			passed[$scenario]=1
			verdict="pass"
		else
			passed[$scenario]=0
			verdict="FAIL"
			status=1
		fi
	fi
	printf '%s: median %s ms (samples: %s)' "$scenario" "${median_ms[$scenario]}" "${samples_ms[$scenario]}"
	if [ -n "${threshold_ms[$scenario]:-}" ] && [ "$scenario" != "none" ]; then
		printf ' threshold %s ms -> %s' "${threshold_ms[$scenario]}" "$verdict"
	fi
	printf '\n'
done

if [ "$status" -ne 0 ]; then
	printf 'startup budget FAILED\n' >&2
	for scenario in "${scenario_list[@]}"; do
		if [ "${passed[$scenario]:-1}" = "0" ]; then
			printf '  %s: median %s ms exceeds threshold %s ms\n' \
				"$scenario" "${median_ms[$scenario]}" "${threshold_ms[$scenario]}" >&2
		fi
	done
fi

report_json="$work/report.json"
{
	printf '{\n'
	printf '  "protocol": "fresh HOME/XDG per sample, --startuptime NVIM STARTED, median of --runs",\n'
	printf '  "runs": %d,\n' "$runs"
	printf '  "nvim": "%s",\n' "$(json_escape "$nvim")"
	printf '  "version": "%s",\n' "$(json_escape "$("$nvim" --version 2>/dev/null | head -n 1)")"
	printf '  "scenarios": {'
	first_scenario=1
	for scenario in "${scenario_list[@]}"; do
		[ "$first_scenario" -eq 1 ] && first_scenario=0 || printf ','
		printf '\n    "%s": {"samples_ms": [%s], "median_ms": %s' \
			"$scenario" "${samples_ms[$scenario]}" "${median_ms[$scenario]}"
		if [ "$scenario" != "none" ] && [ -n "${threshold_ms[$scenario]:-}" ]; then
			if [ "${passed[$scenario]}" = "1" ]; then
				printf ', "threshold_ms": %s, "passed": true' "${threshold_ms[$scenario]}"
			else
				printf ', "threshold_ms": %s, "passed": false' "${threshold_ms[$scenario]}"
			fi
		else
			printf ', "threshold_ms": null, "passed": null'
		fi
		printf '}'
	done
	printf '\n  }\n}\n'
} >"$report_json"

if [ -n "$json_path" ]; then
	cp "$report_json" "$json_path"
fi
if [ "$status" -ne 0 ]; then
	exit 1
fi
exit 0
