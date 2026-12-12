//! Tool registry: the single source of truth for MCP tool schemas, argument
//! validation and the command line behind each tool.
//!
//! `tools/list` descriptors, `tools/call` validation and the argument vector
//! are all derived from the same [`Tool::params`] entries, so the advertised
//! schema cannot drift from what the server accepts. Output contracts are
//! documented in the crate README; this module only records the top-level JSON
//! kind so a CLI that ignores `--json` fails loudly instead of returning a TUI
//! dump.

use serde_json::{json, Map, Value};

/// Expected top-level JSON value produced by a tool's `--json` output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    Object,
    Array,
}

impl OutputKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Object => "JSON 对象",
            Self::Array => "JSON 数组",
        }
    }

    fn matches(self, value: &Value) -> bool {
        match self {
            Self::Object => value.is_object(),
            Self::Array => value.is_array(),
        }
    }
}

/// The JSON type and validation rule for one tool argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    /// Free-form string without NUL bytes.
    String,
    /// Directory path; empty and option-like (leading `-`) values are rejected
    /// so a value can never be mistaken for another command-line flag.
    Path,
    /// Integer restricted to an inclusive range.
    Integer { min: i64, max: i64 },
}

/// One tool argument. Advertised schema and validation are both generated from
/// this value.
#[derive(Debug)]
pub struct Param {
    pub name: &'static str,
    pub description: &'static str,
    pub kind: ParamKind,
    pub required: bool,
}

/// A read-only Mayon tool.
#[derive(Debug)]
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub params: &'static [Param],
    /// Builds the child command. Only receives parameters that passed
    /// [`validate`], and every argument stays a separate `argv` entry.
    pub command: fn(&Arguments) -> CommandSpec,
    /// Exit codes that still mean "a report was produced", e.g. `mayon-doctor`
    /// exits 1/2 for warn/fail while printing valid JSON.
    pub ok_exit_codes: &'static [i32],
    /// Top-level JSON kind of the `--json` payload.
    pub output: OutputKind,
}

/// A child process invocation; never assembled or parsed by a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: &'static str,
    pub args: Vec<String>,
}

impl CommandSpec {
    fn from_static(program: &'static str, args: &[&str]) -> Self {
        Self {
            program,
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    /// Human-readable rendering for diagnostics. It is never executed.
    pub fn render(&self) -> String {
        if self.args.is_empty() {
            return self.program.to_owned();
        }
        format!("{} {}", self.program, self.args.join(" "))
    }
}

/// Arguments that already passed [`validate`].
#[derive(Debug, Clone, Default)]
pub struct Arguments(Map<String, Value>);

impl Arguments {
    pub fn string(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(Value::as_str)
    }

    pub fn integer(&self, name: &str) -> Option<i64> {
        self.0.get(name).and_then(Value::as_i64)
    }
}

/// Validate `arguments` against `tool`'s declared parameters.
///
/// Failures are tool execution errors (MCP `isError: true`) because they are
/// input validation issues the model can correct, not protocol errors.
pub fn validate(tool: &Tool, arguments: Option<&Value>) -> Result<Arguments, String> {
    let object = match arguments {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(object)) => object.clone(),
        Some(_) => return Err("arguments 必须是 JSON 对象".to_owned()),
    };
    let accepted: Vec<&str> = tool.params.iter().map(|param| param.name).collect();
    for key in object.keys() {
        if !accepted.contains(&key.as_str()) {
            return Err(if accepted.is_empty() {
                format!("`{}` 不接受参数，收到未知参数 `{key}`", tool.name)
            } else {
                format!(
                    "`{}` 的未知参数 `{key}`；可用参数：{}",
                    tool.name,
                    accepted.join(", ")
                )
            });
        }
    }
    for param in tool.params {
        match object.get(param.name) {
            None if param.required => {
                return Err(format!("缺少必需参数 `{}`", param.name));
            }
            None => {}
            Some(value) => validate_value(param, value)?,
        }
    }
    Ok(Arguments(object))
}

fn validate_value(param: &Param, value: &Value) -> Result<(), String> {
    match param.kind {
        ParamKind::String => {
            let Some(text) = value.as_str() else {
                return Err(format!("参数 `{}` 必须是字符串", param.name));
            };
            reject_nul(param.name, text)
        }
        ParamKind::Path => {
            let Some(text) = value.as_str() else {
                return Err(format!("参数 `{}` 必须是目录路径字符串", param.name));
            };
            if text.is_empty() {
                return Err(format!("参数 `{}` 不能为空", param.name));
            }
            if text.starts_with('-') {
                return Err(format!(
                    "参数 `{}` 必须是以目录为主的路径，不能是以 `-` 开头的选项值",
                    param.name
                ));
            }
            reject_nul(param.name, text)
        }
        ParamKind::Integer { min, max } => {
            let Some(number) = value.as_i64() else {
                return Err(format!("参数 `{}` 必须是整数", param.name));
            };
            if number < min || number > max {
                return Err(format!(
                    "参数 `{}` 必须在 {min} 到 {max} 之间，收到 {number}",
                    param.name
                ));
            }
            Ok(())
        }
    }
}

fn reject_nul(name: &str, text: &str) -> Result<(), String> {
    if text.contains('\0') {
        return Err(format!("参数 `{name}` 不能包含 NUL 字节"));
    }
    Ok(())
}

/// Build the JSON Schema for a tool's arguments from its [`Param`] list.
pub fn input_schema(tool: &Tool) -> Value {
    if tool.params.is_empty() {
        // MCP recommends this exact shape for parameterless tools.
        return json!({"type": "object", "additionalProperties": false});
    }
    let mut properties = Map::new();
    let mut required = Vec::new();
    for param in tool.params {
        properties.insert(param.name.to_owned(), param_schema(param));
        if param.required {
            required.push(Value::String(param.name.to_owned()));
        }
    }
    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = Value::Array(required);
    }
    schema
}

fn param_schema(param: &Param) -> Value {
    match param.kind {
        ParamKind::String => json!({"type": "string", "description": param.description}),
        ParamKind::Path => json!({
            "type": "string",
            "minLength": 1,
            "description": param.description,
        }),
        ParamKind::Integer { min, max } => json!({
            "type": "integer",
            "minimum": min,
            "maximum": max,
            "description": param.description,
        }),
    }
}

/// One `tools/list` entry.
pub fn descriptor(tool: &Tool) -> Value {
    json!({
        "name": tool.name,
        "title": tool.title,
        "description": tool.description,
        "inputSchema": input_schema(tool),
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": false,
        },
    })
}

/// The `tools/list` result.
pub fn list_response() -> Value {
    json!({"tools": TOOLS.iter().map(descriptor).collect::<Vec<_>>()})
}

pub fn find(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// Whether `payload` matches the tool's documented top-level JSON kind.
pub fn output_matches(tool: &Tool, payload: &Value) -> bool {
    tool.output.matches(payload)
}

fn doctor_command(_: &Arguments) -> CommandSpec {
    CommandSpec::from_static("mayon-doctor", &["--json"])
}

fn git_command(arguments: &Arguments) -> CommandSpec {
    let mut args = vec!["--json".to_owned()];
    if let Some(root) = arguments.string("root") {
        args.push("--root".to_owned());
        args.push(root.to_owned());
    }
    if let Some(depth) = arguments.integer("depth") {
        args.push("--depth".to_owned());
        args.push(depth.to_string());
    }
    CommandSpec {
        program: "mayon-git",
        args,
    }
}

fn ports_command(_: &Arguments) -> CommandSpec {
    CommandSpec::from_static("mayon-tools", &["ports", "--json"])
}

fn keys_command(_: &Arguments) -> CommandSpec {
    CommandSpec::from_static("mayon-tools", &["keys", "list", "--json"])
}

fn docker_command(_: &Arguments) -> CommandSpec {
    CommandSpec::from_static("mayon-tools", &["docker", "df", "--json"])
}

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "mayon_doctor",
        title: "Mayon host health",
        description: "Read-only health report for this NixOS/Umbriel host: current and booted \
            generation, failed systemd units, disk, memory/swap, battery, thermal zones, load and \
            this boot's journal errors. Returns the `mayon-doctor --json` object as text (fields: \
            version, generated_at, checks[], summary, exit_code). Exit status 1 or 2 still carries \
            a complete report and is not a tool error. Takes no arguments; interactive `--watch` \
            refresh is deliberately not exposed. If a check needs fixing, report the failing \
            check; this tool never changes the system.",
        params: &[],
        command: doctor_command,
        ok_exit_codes: &[0, 1, 2],
        output: OutputKind::Object,
    },
    Tool {
        name: "mayon_git",
        title: "Mayon git repository overview",
        description: "Read-only overview of the git repositories under one directory: path, \
            branch, staged/unstaged/untracked counts, ahead/behind tracking and last commit. Runs \
            `mayon-git --json` and returns its JSON object as text (fields: repos[] with path, \
            branch, staged, unstaged, untracked, ahead, behind, last_commit_epoch, subject, error, \
            and summary with repos, dirty). Never fetches, stages, commits or writes a repository. \
            Omit both arguments to scan the mayon-mcp working directory three levels deep.",
        params: &[
            Param {
                name: "root",
                description: "Directory to scan for repositories; relative paths resolve against \
                    the mayon-mcp working directory. Defaults to `.`.",
                kind: ParamKind::Path,
                required: false,
            },
            Param {
                name: "depth",
                description: "Directory levels below the root to scan; 0 checks only the root \
                    itself. Defaults to 3.",
                kind: ParamKind::Integer { min: 0, max: 32 },
                required: false,
            },
        ],
        command: git_command,
        ok_exit_codes: &[0],
        output: OutputKind::Object,
    },
    Tool {
        name: "mayon_ports",
        title: "Mayon listening ports",
        description: "List listening TCP/UDP sockets and their owning processes on this host by \
            running `mayon-tools ports --json`. Returns a JSON array of listeners; each item has \
            protocol (\"TCP\" or \"UDP\"), address, port, pid (number or null), process, and may \
            include command, user, age, cwd and docker fields. Takes no arguments. Read-only: it \
            only inspects /proc and never maps or closes a port.",
        params: &[],
        command: ports_command,
        ok_exit_codes: &[0],
        output: OutputKind::Array,
    },
    Tool {
        name: "mayon_keys",
        title: "Mayon Umbriel key bindings",
        description: "Read the generated Umbriel key-binding reference by running \
            `mayon-tools keys list --json`. Returns a JSON array of bindings; each item has mode, \
            kind, raw, chord, group, description and conflict. Takes no arguments. Read-only: it \
            only reads the generated bindings file and never edits it.",
        params: &[],
        command: keys_command,
        ok_exit_codes: &[0],
        output: OutputKind::Array,
    },
    Tool {
        name: "mayon_docker",
        title: "Mayon Docker and VM space overview",
        description: "Read-only Docker and libvirt space overview by running \
            `mayon-tools docker df --json`. Returns a JSON object with docker.containers, \
            docker.images, docker.volumes and docker.build_cache arrays (each entry carries id or \
            name, size, reclaimable bytes and a blocked reason), docker.space with layers_size and \
            reclaimable bytes, and vm with libvirt connections, disk rows and space totals. It never \
            cleans, deletes, starts or stops anything, and a stopped Docker daemon is reported in \
            the JSON instead of being woken.",
        params: &[],
        command: docker_command,
        ok_exit_codes: &[0],
        output: OutputKind::Object,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> &'static Tool {
        find(name).unwrap_or_else(|| panic!("missing tool {name}"))
    }

    fn command(name: &str, arguments: Value) -> CommandSpec {
        let tool = tool(name);
        let arguments = validate(tool, Some(&arguments)).expect("arguments must validate");
        (tool.command)(&arguments)
    }

    fn dummy_command(_: &Arguments) -> CommandSpec {
        CommandSpec::from_static("true", &[])
    }

    static REQUIRED_PARAMS: &[Param] = &[Param {
        name: "target",
        description: "test target",
        kind: ParamKind::String,
        required: true,
    }];

    #[test]
    fn registry_names_are_valid_and_unique() {
        let mut names = std::collections::HashSet::new();
        for tool in TOOLS {
            assert!(names.insert(tool.name), "duplicate tool name {}", tool.name);
            assert!((1..=128).contains(&tool.name.len()), "{}", tool.name);
            assert!(
                tool.name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
                "invalid tool name {}",
                tool.name
            );
            assert!(!tool.description.is_empty());
            assert!(!tool.title.is_empty());
        }
    }

    #[test]
    fn list_and_call_schemas_agree_with_params() {
        for tool in TOOLS {
            let schema = input_schema(tool);
            assert_eq!(schema["type"], "object");
            assert_eq!(schema["additionalProperties"], false);
            if tool.params.is_empty() {
                assert!(schema.get("properties").is_none());
                assert!(schema.get("required").is_none());
                continue;
            }
            let properties = schema["properties"].as_object().expect("properties object");
            assert_eq!(properties.len(), tool.params.len());
            for param in tool.params {
                assert!(
                    properties.contains_key(param.name),
                    "{} misses {}",
                    tool.name,
                    param.name
                );
            }
            let required: Vec<&str> = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let expected: Vec<&str> = tool
                .params
                .iter()
                .filter(|param| param.required)
                .map(|param| param.name)
                .collect();
            assert_eq!(required, expected, "{} required mismatch", tool.name);
        }
    }

    #[test]
    fn descriptors_are_read_only() {
        for tool in TOOLS {
            let descriptor = descriptor(tool);
            assert_eq!(descriptor["annotations"]["readOnlyHint"], true);
            assert_eq!(descriptor["annotations"]["destructiveHint"], false);
            assert_eq!(descriptor["name"], tool.name);
        }
        assert_eq!(
            list_response()["tools"]
                .as_array()
                .expect("tools array")
                .len(),
            TOOLS.len()
        );
    }

    #[test]
    fn command_construction_is_exact_and_shell_free() {
        assert_eq!(
            command("mayon_doctor", json!({})).render(),
            "mayon-doctor --json"
        );
        assert_eq!(command("mayon_git", json!({})).render(), "mayon-git --json");
        assert_eq!(
            command("mayon_git", json!({"root": "/srv/repos", "depth": 2})),
            CommandSpec {
                program: "mayon-git",
                args: ["--json", "--root", "/srv/repos", "--depth", "2"]
                    .iter()
                    .map(|arg| (*arg).to_owned())
                    .collect(),
            }
        );
        assert_eq!(
            command("mayon_git", json!({"depth": 0})).render(),
            "mayon-git --json --depth 0"
        );
        assert_eq!(
            command("mayon_ports", json!({})).render(),
            "mayon-tools ports --json"
        );
        assert_eq!(
            command("mayon_keys", json!({})).render(),
            "mayon-tools keys list --json"
        );
        assert_eq!(
            command("mayon_docker", json!({})).render(),
            "mayon-tools docker df --json"
        );
    }

    #[test]
    fn path_values_stay_one_argument_even_with_shell_metacharacters() {
        let spec = command("mayon_git", json!({"root": "/tmp/a; touch /tmp/pwned"}));
        assert_eq!(spec.args, ["--json", "--root", "/tmp/a; touch /tmp/pwned"]);
    }

    #[test]
    fn doctor_exit_codes_include_warn_and_fail_reports() {
        assert_eq!(tool("mayon_doctor").ok_exit_codes, [0, 1, 2]);
        assert_eq!(tool("mayon_git").ok_exit_codes, [0]);
        assert_eq!(tool("mayon_ports").ok_exit_codes, [0]);
        assert_eq!(tool("mayon_keys").ok_exit_codes, [0]);
        assert_eq!(tool("mayon_docker").ok_exit_codes, [0]);
    }

    #[test]
    fn output_kinds_match_the_documented_contract() {
        assert_eq!(tool("mayon_doctor").output, OutputKind::Object);
        assert_eq!(tool("mayon_git").output, OutputKind::Object);
        assert_eq!(tool("mayon_ports").output, OutputKind::Array);
        assert_eq!(tool("mayon_keys").output, OutputKind::Array);
        assert_eq!(tool("mayon_docker").output, OutputKind::Object);
        assert!(output_matches(tool("mayon_ports"), &json!([])));
        assert!(!output_matches(tool("mayon_ports"), &json!({})));
        assert!(output_matches(tool("mayon_doctor"), &json!({})));
        assert!(!output_matches(tool("mayon_doctor"), &json!([])));
    }

    #[test]
    fn parameterless_tools_reject_unknown_arguments() {
        let error = validate(tool("mayon_doctor"), Some(&json!({"watch": true})))
            .expect_err("watch must be rejected");
        assert!(error.contains("watch"));
        assert!(error.contains("不接受参数"));
        for name in ["mayon_ports", "mayon_keys", "mayon_docker"] {
            assert!(validate(tool(name), Some(&json!({"x": 1}))).is_err());
        }
    }

    #[test]
    fn optional_git_arguments_are_validated() {
        assert!(validate(tool("mayon_git"), None).is_ok());
        assert!(validate(tool("mayon_git"), Some(&json!({}))).is_ok());
        assert!(validate(tool("mayon_git"), Some(&json!({"root": "/tmp"}))).is_ok());
        assert!(validate(tool("mayon_git"), Some(&json!({"depth": 0}))).is_ok());
        assert!(validate(tool("mayon_git"), Some(&json!({"depth": 32}))).is_ok());

        for bad in [
            json!({"depth": 33}),
            json!({"depth": -1}),
            json!({"depth": 1.5}),
            json!({"depth": "3"}),
            json!({"root": ""}),
            json!({"root": "-rf"}),
            json!({"root": 1}),
            json!({"unknown": true}),
            json!({"root": "/tmp", "depth": 2, "extra": 1}),
        ] {
            assert!(
                validate(tool("mayon_git"), Some(&bad)).is_err(),
                "should reject {bad}"
            );
        }
    }

    #[test]
    fn nul_bytes_are_rejected() {
        let bad = json!({"root": "/tmp/a\0b"});
        assert!(validate(tool("mayon_git"), Some(&bad)).is_err());
    }

    #[test]
    fn arguments_must_be_an_object() {
        for bad in [json!("x"), json!([1]), json!(1), json!(true)] {
            assert!(validate(tool("mayon_git"), Some(&bad)).is_err());
        }
    }

    #[test]
    fn required_parameters_are_enforced() {
        let tool = Tool {
            name: "test_tool",
            title: "Test",
            description: "test",
            params: REQUIRED_PARAMS,
            command: dummy_command,
            ok_exit_codes: &[0],
            output: OutputKind::Object,
        };
        assert!(validate(&tool, Some(&json!({}))).is_err());
        assert!(validate(&tool, Some(&json!({"target": "x"}))).is_ok());
        assert!(validate(&tool, Some(&json!({"target": 1}))).is_err());
    }
}
