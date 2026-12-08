//! Lexer, parser, static type checker, and security checks for GitHub Actions `${{ }}`
//! expressions.
//!
//! Lexing and parsing follow GitHub's cross-language expression specification
//! (`actions/expressions`), including numeric literals (decimal, hex, octal, binary, leading-dot,
//! signed `Infinity`), case-sensitive keywords (`true`, `false`, `null`, `NaN`, `Infinity`) outside
//! property names, wildcard indexing (`a.*`, `a[*]`), and the 50-level nesting limit.
//!
//! Built-in context types (`github`, `runner`, `strategy`, `job`, `steps`, `needs`, `jobs`,
//! `matrix`, `inputs`, `env`, `vars`, `secrets`) are represented as allocation-free [`ExprType`]
//! variants that resolve against static tables or borrowed scope maps, avoiding per-expression
//! hash map allocations.

use std::borrow::Cow;

use biome_rowan::TextRange;
use biome_string_case::StrLikeExtension;
use rustc_hash::{FxHashMap, FxHashSet};

use super::WorkflowIssue;
use super::template_schema::AllowedMask;

/// Maximum expression nesting depth enforced by GitHub's expression parser.
const MAX_PARSER_DEPTH: usize = 50;

/// Every named context GitHub defines, used to distinguish a misspelled context from one that is
/// unavailable in a field.
const KNOWN_CONTEXTS: &[&str] = &[
    "env", "github", "inputs", "job", "jobs", "matrix", "needs", "runner", "secrets", "steps",
    "strategy", "vars",
];

/// Built-in functions available in every field, with `(min, max)` argument counts.
const BUILTIN_FUNCTIONS: &[(&str, usize, usize)] = &[
    ("case", 3, usize::MAX),
    ("contains", 2, 2),
    ("endswith", 2, 2),
    ("format", 1, 255),
    ("fromjson", 1, 1),
    ("join", 1, 2),
    ("startswith", 2, 2),
    ("tojson", 1, 1),
];

/// Extension functions allowed only when enabled by the field's schema `context`.
const EXTENSION_FUNCTIONS: &[&str] = &["always", "cancelled", "failure", "hashfiles", "success"];

/// Known properties of the `github` context (all ASCII lowercase) and their static types.
const GITHUB_PROPERTIES: &[(&str, StaticKind)] = &[
    ("action", StaticKind::String),
    ("action_path", StaticKind::String),
    ("action_ref", StaticKind::String),
    ("action_repository", StaticKind::String),
    ("action_status", StaticKind::String),
    ("actor", StaticKind::String),
    ("actor_id", StaticKind::String),
    ("api_url", StaticKind::String),
    ("base_ref", StaticKind::String),
    ("env", StaticKind::String),
    ("event", StaticKind::AnyObject),
    ("event_name", StaticKind::String),
    ("event_path", StaticKind::String),
    ("graphql_url", StaticKind::String),
    ("head_ref", StaticKind::String),
    ("job", StaticKind::String),
    ("path", StaticKind::String),
    ("ref", StaticKind::String),
    ("ref_name", StaticKind::String),
    ("ref_protected", StaticKind::Bool),
    ("ref_type", StaticKind::String),
    ("repository", StaticKind::String),
    ("repository_id", StaticKind::String),
    ("repository_owner", StaticKind::String),
    ("repository_owner_id", StaticKind::String),
    ("repositoryurl", StaticKind::String),
    ("retention_days", StaticKind::String),
    ("run_attempt", StaticKind::String),
    ("run_id", StaticKind::String),
    ("run_number", StaticKind::String),
    ("secret_source", StaticKind::String),
    ("server_url", StaticKind::String),
    ("sha", StaticKind::String),
    ("token", StaticKind::String),
    ("triggering_actor", StaticKind::String),
    ("workflow", StaticKind::String),
    ("workflow_ref", StaticKind::String),
    ("workflow_sha", StaticKind::String),
    ("workspace", StaticKind::String),
];

/// Known properties of the `runner` context (all strings).
const RUNNER_PROPERTIES: &[&str] = &[
    "arch",
    "debug",
    "environment",
    "name",
    "os",
    "temp",
    "tool_cache",
    "workspace",
];

/// Known properties of the `strategy` context.
const STRATEGY_PROPERTIES: &[(&str, StaticKind)] = &[
    ("fail-fast", StaticKind::Bool),
    ("job-index", StaticKind::Number),
    ("job-total", StaticKind::Number),
    ("max-parallel", StaticKind::Number),
];

/// Known top-level properties of the `job` context.
const JOB_PROPERTIES: &[(&str, StaticKind)] = &[
    ("check_run_id", StaticKind::String),
    ("container", StaticKind::AnyObject),
    ("services", StaticKind::AnyObject),
    ("status", StaticKind::String),
    ("workflow_file_path", StaticKind::String),
    ("workflow_ref", StaticKind::String),
    ("workflow_repository", StaticKind::String),
    ("workflow_sha", StaticKind::String),
];

/// Untrusted context property paths (normalized with `*` for array elements) that allow code or
/// shell injection when interpolated directly into a script or code-execution action input.
///
/// Sources: GitHub Security Lab untrusted-input research, CodeQL Actions queries, and actionlint.
const UNTRUSTED_INJECTION_PATHS: &[&str] = &[
    "github.head_ref",
    "github.event.issue.title",
    "github.event.issue.body",
    "github.event.pull_request.title",
    "github.event.pull_request.body",
    "github.event.pull_request.head.ref",
    "github.event.pull_request.head.label",
    "github.event.pull_request.head.repo.default_branch",
    "github.event.comment.body",
    "github.event.review.body",
    "github.event.review_comment.body",
    "github.event.discussion.title",
    "github.event.discussion.body",
    "github.event.head_commit.message",
    "github.event.head_commit.author.name",
    "github.event.head_commit.author.email",
    "github.event.head_commit.committer.name",
    "github.event.head_commit.committer.email",
    "github.event.commits.*.message",
    "github.event.commits.*.author.name",
    "github.event.commits.*.author.email",
    "github.event.commits.*.committer.name",
    "github.event.commits.*.committer.email",
    "github.event.pages.*.page_name",
    "github.event.workflow_run.head_branch",
    "github.event.workflow_run.head_repository.default_branch",
    "github.event.workflow_run.display_title",
    "github.event.workflow_run.head_commit.message",
    "github.event.workflow_run.head_commit.author.name",
    "github.event.workflow_run.head_commit.author.email",
    "github.event.workflow_run.head_commit.committer.name",
    "github.event.workflow_run.head_commit.committer.email",
];

/// Static type inferred for a GitHub Actions expression or context property.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprType {
    Any,
    Null,
    Bool,
    Number,
    String,
    Array(Box<Self>),
    /// Result of an object/array wildcard filter (`a.*` or `a[*]`), which supports chained
    /// property dereference (`a.*.prop` maps `.prop` across every element).
    FilteredArray(Box<Self>),
    /// Allocation-free representation of `{ string => string }` (`env`, `vars`, `secrets`, `outputs`).
    OpenStringMap,
    /// Allocation-free representation of `{ string => any }` (`github.event`, dynamic objects).
    AnyObject,
    /// Allocation-free built-in context root or entry types.
    BuiltinGithub,
    BuiltinRunner,
    BuiltinStrategy,
    BuiltinJob,
    BuiltinSteps,
    BuiltinStepEntry,
    BuiltinNeedsOrJobs,
    BuiltinJobEntry,
    /// Borrowed references to the job's static `matrix` or workflow's `inputs` type maps.
    MatrixContext,
    InputsContext,
    /// Closed or partially known object inferred from YAML matrix values or `fromJSON(...)`.
    Object(ObjectShape),
}

/// Static shape of an inferred object value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectShape {
    /// Known lowercase property names mapped to their inferred types.
    pub fields: FxHashMap<String, ExprType>,
    /// Type of any other property when the object is open, or `None` when closed to `fields`.
    pub rest: Option<Box<ExprType>>,
}

impl ObjectShape {
    pub fn closed(fields: FxHashMap<String, ExprType>) -> Self {
        Self { fields, rest: None }
    }
}

impl ExprType {
    /// Combines two types inferred from different branches or matrix rows.
    pub fn merge(self, other: Self) -> Self {
        if self == other {
            return self;
        }
        match (self, other) {
            (Self::Any, _) | (_, Self::Any) => Self::Any,
            (Self::Array(a), Self::Array(b)) => Self::Array(Box::new(a.merge(*b))),
            (Self::FilteredArray(a) | Self::Array(a), Self::FilteredArray(b))
            | (Self::FilteredArray(a), Self::Array(b)) => {
                Self::FilteredArray(Box::new(a.merge(*b)))
            }
            (Self::Object(mut a), Self::Object(b)) => {
                for (key, value) in b.fields {
                    match a.fields.remove(&key) {
                        Some(existing) => {
                            a.fields.insert(key, existing.merge(value));
                        }
                        None => {
                            a.fields.insert(key, value);
                        }
                    }
                }
                a.rest = match (a.rest, b.rest) {
                    (Some(x), Some(y)) => Some(Box::new(x.merge(*y))),
                    (Some(x), None) | (None, Some(x)) => Some(x),
                    (None, None) => None,
                };
                Self::Object(a)
            }
            (a, b) if a.is_object_like() && b.is_object_like() => Self::AnyObject,
            _ => Self::Any,
        }
    }

    const fn is_object_like(&self) -> bool {
        matches!(
            self,
            Self::OpenStringMap
                | Self::AnyObject
                | Self::BuiltinGithub
                | Self::BuiltinRunner
                | Self::BuiltinStrategy
                | Self::BuiltinJob
                | Self::BuiltinSteps
                | Self::BuiltinStepEntry
                | Self::BuiltinNeedsOrJobs
                | Self::BuiltinJobEntry
                | Self::MatrixContext
                | Self::InputsContext
                | Self::Object(_)
        )
    }

    const fn is_array_like(&self) -> bool {
        matches!(self, Self::Array(_) | Self::FilteredArray(_))
    }

    const fn type_label(&self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Null => "null",
            Self::Bool => "boolean",
            Self::Number => "number",
            Self::String => "string",
            Self::Array(_) | Self::FilteredArray(_) => "array",
            Self::OpenStringMap
            | Self::AnyObject
            | Self::BuiltinGithub
            | Self::BuiltinRunner
            | Self::BuiltinStrategy
            | Self::BuiltinJob
            | Self::BuiltinSteps
            | Self::BuiltinStepEntry
            | Self::BuiltinNeedsOrJobs
            | Self::BuiltinJobEntry
            | Self::MatrixContext
            | Self::InputsContext
            | Self::Object(_) => "object",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum StaticKind {
    Bool,
    Number,
    String,
    AnyObject,
}

impl StaticKind {
    const fn to_type(self) -> ExprType {
        match self {
            Self::Bool => ExprType::Bool,
            Self::Number => ExprType::Number,
            Self::String => ExprType::String,
            Self::AnyObject => ExprType::AnyObject,
        }
    }
}

/// Static knowledge available for validating context references and types in one expression site.
///
/// Job IDs, step IDs, matrix keys, input names, and secret names are stored in ASCII lowercase
/// because GitHub Actions expression property access is case-insensitive.
#[derive(Debug, Default)]
pub struct ExprScope<'a> {
    pub job_needs: Option<&'a FxHashSet<String>>,
    /// Declared job outputs per lowercase job ID (only for regular jobs in this workflow whose
    /// outputs are statically known).
    pub job_outputs: Option<&'a FxHashMap<String, Option<FxHashSet<String>>>>,
    /// All job IDs in the workflow (lowercase), used for `jobs.<id>` in `workflow_call.outputs`.
    pub all_jobs: Option<&'a FxHashSet<String>>,
    pub available_steps: Option<&'a FxHashSet<String>>,
    /// Inferred types of static matrix properties, or `None` when the matrix is dynamic.
    pub matrix_types: Option<&'a FxHashMap<String, ExprType>>,
    pub matrix_is_dynamic: bool,
    /// Declared workflow inputs (lowercase name -> inferred type).
    pub workflow_inputs: Option<&'a FxHashMap<String, ExprType>>,
    /// True when the set of valid `inputs.*` names is closed.
    pub inputs_closed: bool,
    /// Declared `workflow_call.secrets` (lowercase), set only when `workflow_call` is the sole
    /// trigger and explicitly declares a `secrets:` mapping.
    pub workflow_call_secrets: Option<&'a FxHashSet<String>>,
    /// True when the expression is interpolated into a shell `run:` script or a code-execution
    /// action input such as `actions/github-script`'s `with.script`.
    pub in_code_sink: bool,
    /// True when the expression is specifically inside a shell `run:` script (for direct secret
    /// interpolation checks).
    pub in_run_script: bool,
    /// True when the field expects a scalar template string (rejects raw object/array
    /// interpolation such as `run: echo ${{ vars }}`).
    pub expects_scalar_template: bool,
    /// Expected type when the entire field is a single `${{ expr }}` (for example, `number` on
    /// `timeout-minutes` or a typed `workflow_call` input default).
    pub expected_type: Option<ExpectedFieldType>,
}

/// Expected type for a field whose entire value is a single expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedFieldType {
    Bool,
    Number,
    RunsOn,
}

/// Parsed GitHub Actions expression AST.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr<'a> {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Context(&'a str),
    Call {
        name: &'a str,
        args: Vec<Self>,
    },
    Index {
        object: Box<Self>,
        index: Box<Self>,
    },
    Dereference {
        object: Box<Self>,
        property: &'a str,
    },
    Wildcard(Box<Self>),
    Not(Box<Self>),
    Binary {
        op: BinaryOp,
        left: Box<Self>,
        right: Box<Self>,
    },
    Logical {
        op: LogicalOp,
        args: Vec<Self>,
    },
    Group(Box<Self>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOp {
    And,
    Or,
}

/// Validates all `${{ ... }}` expressions inside a string value.
pub fn validate_embedded_expressions(
    text: &str,
    range: TextRange,
    allowed: AllowedMask,
    scope: &ExprScope<'_>,
    issues: &mut Vec<WorkflowIssue>,
) {
    let mut cursor = 0;
    while let Some(rel_start) = text[cursor..].find("${{") {
        let open = cursor + rel_start;
        let expr_start = open + 3;
        let Some(expr_end) = find_expression_end(text, expr_start) else {
            issues.push(WorkflowIssue::new(
                range,
                "Unclosed GitHub Actions expression `${{`.",
                "Add the matching `}}` delimiter to close the expression.",
            ));
            return;
        };
        let expr_src = text[expr_start..expr_end].trim();
        let is_whole_value = open == 0 && expr_end + 2 == text.len();
        validate_single_expression(
            expr_src,
            range,
            allowed,
            scope,
            is_whole_value,
            false,
            issues,
        );
        cursor = expr_end + 2;
    }
}

/// Validates an `if:` condition, which may be bare expression syntax or wrapped in `${{ }}`.
pub fn validate_if_expression(
    text: &str,
    range: TextRange,
    allowed: AllowedMask,
    scope: &ExprScope<'_>,
    issues: &mut Vec<WorkflowIssue>,
) {
    if text.trim().is_empty() {
        return;
    }
    if text.contains("${{") {
        // Any character outside a single `${{ ... }}` (including leading/trailing whitespace or
        // multiple `${{ }}` blocks) causes GitHub to wrap the condition in `format(...)`, turning
        // it into a non-empty string that always evaluates to truthy.
        let mut cursor = 0;
        let mut spans = Vec::new();
        while let Some(rel_start) = text[cursor..].find("${{") {
            let open = cursor + rel_start;
            let body = open + 3;
            let Some(close) = find_expression_end(text, body) else {
                issues.push(WorkflowIssue::new(
                    range,
                    "Unclosed GitHub Actions expression `${{`.",
                    "Add the matching `}}` delimiter to close the expression.",
                ));
                return;
            };
            spans.push((open, body, close));
            cursor = close + 2;
        }

        let single_exact = spans.len() == 1 && spans[0].0 == 0 && spans[0].2 + 2 == text.len();
        if !single_exact {
            issues.push(WorkflowIssue::new(
                range,
                "Condition contains text or whitespace outside `${{ }}`, so it always evaluates to true.",
                "Put the entire condition inside a single `${{ ... }}` without leading or trailing characters, or omit `${{ }}`.",
            ));
        }

        for (_, body, close) in spans {
            let expr_src = text[body..close].trim();
            validate_single_expression(
                expr_src,
                range,
                allowed,
                scope,
                single_exact,
                single_exact,
                issues,
            );
        }
    } else {
        validate_single_expression(text.trim(), range, allowed, scope, true, true, issues);
    }
}

/// Parses a single GitHub Actions expression string into an [`Expr`] AST.
pub fn parse_expression(expr: &str) -> Result<Expr<'_>, String> {
    let tokens = lex_expression(expr)?;
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let ast = parser.parse_expression()?;
    if parser.pos < parser.tokens.len() {
        return Err("Unexpected trailing token in GitHub Actions expression.".to_owned());
    }
    Ok(ast)
}

/// Finds the byte index of the closing `}}` outside single-quoted string literals.
fn find_expression_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = start;
    let mut in_string = false;
    while i < bytes.len() {
        if in_string {
            if bytes[i] == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                in_string = false;
            }
            i += 1;
        } else if bytes[i] == b'\'' {
            in_string = true;
            i += 1;
        } else if bytes[i] == b'}' && i + 1 < bytes.len() && bytes[i + 1] == b'}' {
            return Some(i);
        } else {
            i += 1;
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq)]
enum Token<'a> {
    Ident(&'a str),
    StringLit(String),
    NumberLit(f64),
    True,
    False,
    Null,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Dot,
    Comma,
    Star,
    Bang,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
}

fn is_boundary(b: u8) -> bool {
    matches!(
        b,
        b'(' | b'['
            | b')'
            | b']'
            | b','
            | b'.'
            | b'!'
            | b'>'
            | b'<'
            | b'='
            | b'&'
            | b'|'
            | b' '
            | b'\t'
            | b'\r'
            | b'\n'
    )
}

fn lex_expression(expr: &str) -> Result<Vec<Token<'_>>, String> {
    let bytes = expr.as_bytes();
    let mut tokens: Vec<Token<'_>> = Vec::with_capacity(bytes.len() / 4 + 1);
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'\'' => {
                i += 1;
                let mut value = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    if bytes[i] == b'\'' {
                        if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                            value.push('\'');
                            i += 2;
                            continue;
                        }
                        i += 1;
                        closed = true;
                        break;
                    }
                    let ch = expr[i..].chars().next().unwrap();
                    value.push(ch);
                    i += ch.len_utf8();
                }
                if !closed {
                    return Err("Unterminated string literal in expression.".to_owned());
                }
                tokens.push(Token::StringLit(value));
            }
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b'[' => {
                tokens.push(Token::LBracket);
                i += 1;
            }
            b']' => {
                tokens.push(Token::RBracket);
                i += 1;
            }
            b',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            b'*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            b'.' => {
                let is_deref = matches!(
                    tokens.last(),
                    Some(Token::Ident(_) | Token::RBracket | Token::RParen | Token::Star)
                );
                if is_deref {
                    tokens.push(Token::Dot);
                    i += 1;
                } else {
                    let start = i;
                    i = scan_number_lexeme(bytes, i);
                    let lexeme = &expr[start..i];
                    let value = parse_number_literal(lexeme)?;
                    tokens.push(Token::NumberLit(value));
                }
            }
            b'-' | b'+' | b'0'..=b'9' => {
                let start = i;
                i = scan_number_lexeme(bytes, i);
                let lexeme = &expr[start..i];
                let value = parse_number_literal(lexeme)?;
                tokens.push(Token::NumberLit(value));
            }
            b'=' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    tokens.push(Token::Eq);
                    i += 2;
                } else {
                    return Err(
                        "Unexpected `=` in expression; use `==` for equality comparison."
                            .to_owned(),
                    );
                }
            }
            b'!' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    tokens.push(Token::Neq);
                    i += 2;
                } else {
                    tokens.push(Token::Bang);
                    i += 1;
                }
            }
            b'<' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    tokens.push(Token::Lte);
                    i += 2;
                } else {
                    tokens.push(Token::Lt);
                    i += 1;
                }
            }
            b'>' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'=' {
                    tokens.push(Token::Gte);
                    i += 2;
                } else {
                    tokens.push(Token::Gt);
                    i += 1;
                }
            }
            b'&' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'&' {
                    tokens.push(Token::And);
                    i += 2;
                } else {
                    return Err(
                        "Unexpected `&` in expression; use `&&` for logical AND.".to_owned()
                    );
                }
            }
            b'|' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'|' {
                    tokens.push(Token::Or);
                    i += 2;
                } else {
                    return Err("Unexpected `|` in expression; use `||` for logical OR.".to_owned());
                }
            }
            b'"' => {
                return Err(
                    "Double-quoted strings are not valid in GitHub Actions expressions; use single quotes instead."
                        .to_owned(),
                );
            }
            _ => {
                let start = i;
                while i < bytes.len() && !is_boundary(bytes[i]) {
                    i += 1;
                }
                let lexeme = &expr[start..i];
                let after_dot = matches!(tokens.last(), Some(Token::Dot));
                if !after_dot {
                    match lexeme {
                        "true" => {
                            tokens.push(Token::True);
                            continue;
                        }
                        "false" => {
                            tokens.push(Token::False);
                            continue;
                        }
                        "null" => {
                            tokens.push(Token::Null);
                            continue;
                        }
                        "NaN" => {
                            tokens.push(Token::NumberLit(f64::NAN));
                            continue;
                        }
                        "Infinity" => {
                            tokens.push(Token::NumberLit(f64::INFINITY));
                            continue;
                        }
                        _ => {}
                    }
                }
                if !is_legal_identifier(lexeme) {
                    return Err(format!(
                        "Unexpected symbol `{lexeme}` in GitHub Actions expression."
                    ));
                }
                tokens.push(Token::Ident(lexeme));
            }
        }
    }

    Ok(tokens)
}

fn scan_number_lexeme(bytes: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < bytes.len() && (!is_boundary(bytes[i]) || bytes[i] == b'.') {
        i += 1;
    }
    i
}

/// Parses a GitHub Actions number literal matching JavaScript's `Number(lexeme)` semantics.
fn parse_number_literal(lexeme: &str) -> Result<f64, String> {
    let invalid = || format!("Invalid numeric literal `{lexeme}` in expression.");
    match lexeme {
        "Infinity" | "+Infinity" => return Ok(f64::INFINITY),
        "-Infinity" => return Ok(f64::NEG_INFINITY),
        _ => {}
    }
    if let Some(hex) = lexeme
        .strip_prefix("0x")
        .or_else(|| lexeme.strip_prefix("0X"))
    {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        return u64::from_str_radix(hex, 16)
            .map(|n| n as f64)
            .or(Ok(f64::INFINITY));
    }
    if let Some(oct) = lexeme
        .strip_prefix("0o")
        .or_else(|| lexeme.strip_prefix("0O"))
    {
        if oct.is_empty() || !oct.bytes().all(|b| matches!(b, b'0'..=b'7')) {
            return Err(invalid());
        }
        return u64::from_str_radix(oct, 8)
            .map(|n| n as f64)
            .or(Ok(f64::INFINITY));
    }
    if let Some(bin) = lexeme
        .strip_prefix("0b")
        .or_else(|| lexeme.strip_prefix("0B"))
    {
        if bin.is_empty() || !bin.bytes().all(|b| matches!(b, b'0' | b'1')) {
            return Err(invalid());
        }
        return u64::from_str_radix(bin, 2)
            .map(|n| n as f64)
            .or(Ok(f64::INFINITY));
    }

    let rest = lexeme
        .strip_prefix('+')
        .or_else(|| lexeme.strip_prefix('-'))
        .unwrap_or(lexeme);
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(idx) => (&rest[..idx], Some(&rest[idx + 1..])),
        None => (rest, None),
    };
    let valid_mantissa = match mantissa.split_once('.') {
        Some((int_part, frac_part)) => {
            (!int_part.is_empty() || !frac_part.is_empty())
                && int_part.bytes().all(|b| b.is_ascii_digit())
                && frac_part.bytes().all(|b| b.is_ascii_digit())
        }
        None => !mantissa.is_empty() && mantissa.bytes().all(|b| b.is_ascii_digit()),
    };
    let valid_exponent = exponent.is_none_or(|exp| {
        let digits = exp
            .strip_prefix('+')
            .or_else(|| exp.strip_prefix('-'))
            .unwrap_or(exp);
        !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
    });
    if !valid_mantissa || !valid_exponent {
        return Err(invalid());
    }
    lexeme.parse::<f64>().map_err(|_| invalid())
}

fn is_legal_identifier(lexeme: &str) -> bool {
    let mut bytes = lexeme.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

struct Parser<'t, 'a> {
    tokens: &'t [Token<'a>],
    pos: usize,
    depth: usize,
}

impl<'t, 'a> Parser<'t, 'a> {
    fn peek(&self) -> Option<&'t Token<'a>> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'t Token<'a>> {
        let token = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(token)
    }

    fn incr_depth(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_PARSER_DEPTH {
            return Err(format!(
                "Expression exceeds GitHub's maximum nesting depth of {MAX_PARSER_DEPTH}."
            ));
        }
        Ok(())
    }

    fn decr_depth(&mut self) {
        self.depth -= 1;
    }

    fn parse_expression(&mut self) -> Result<Expr<'a>, String> {
        self.incr_depth()?;
        let result = self.parse_or();
        self.decr_depth();
        result
    }

    fn parse_or(&mut self) -> Result<Expr<'a>, String> {
        let first = self.parse_and()?;
        if !matches!(self.peek(), Some(Token::Or)) {
            return Ok(first);
        }
        self.incr_depth()?;
        let mut args = vec![first];
        while matches!(self.peek(), Some(Token::Or)) {
            self.next();
            args.push(self.parse_and()?);
        }
        self.decr_depth();
        Ok(Expr::Logical {
            op: LogicalOp::Or,
            args,
        })
    }

    fn parse_and(&mut self) -> Result<Expr<'a>, String> {
        let first = self.parse_equality()?;
        if !matches!(self.peek(), Some(Token::And)) {
            return Ok(first);
        }
        self.incr_depth()?;
        let mut args = vec![first];
        while matches!(self.peek(), Some(Token::And)) {
            self.next();
            args.push(self.parse_equality()?);
        }
        self.decr_depth();
        Ok(Expr::Logical {
            op: LogicalOp::And,
            args,
        })
    }

    fn parse_equality(&mut self) -> Result<Expr<'a>, String> {
        let mut left = self.parse_comparison()?;
        while let Some(op) = match self.peek() {
            Some(Token::Eq) => Some(BinaryOp::Eq),
            Some(Token::Neq) => Some(BinaryOp::Neq),
            _ => None,
        } {
            self.next();
            let right = self.parse_comparison()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr<'a>, String> {
        let mut left = self.parse_unary()?;
        while let Some(op) = match self.peek() {
            Some(Token::Lt) => Some(BinaryOp::Lt),
            Some(Token::Lte) => Some(BinaryOp::Lte),
            Some(Token::Gt) => Some(BinaryOp::Gt),
            Some(Token::Gte) => Some(BinaryOp::Gte),
            _ => None,
        } {
            self.next();
            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr<'a>, String> {
        if matches!(self.peek(), Some(Token::Bang)) {
            self.next();
            self.incr_depth()?;
            let inner = self.parse_unary()?;
            self.decr_depth();
            return Ok(Expr::Not(Box::new(inner)));
        }
        self.parse_index()
    }

    fn parse_index(&mut self) -> Result<Expr<'a>, String> {
        let mut expr = self.parse_call()?;
        let can_index = matches!(expr, Expr::Group(_) | Expr::Call { .. } | Expr::Context(_));
        if !can_index {
            return Ok(expr);
        }

        let mut added_depth = 0usize;
        loop {
            match self.peek() {
                Some(Token::Dot) => {
                    self.next();
                    self.incr_depth()?;
                    added_depth += 1;
                    match self.next() {
                        Some(Token::Ident(prop)) => {
                            expr = Expr::Dereference {
                                object: Box::new(expr),
                                property: prop,
                            };
                        }
                        Some(Token::Star) => {
                            expr = Expr::Wildcard(Box::new(expr));
                        }
                        _ => {
                            return Err(
                                "Expected property name or `*` after `.` in expression.".to_owned()
                            );
                        }
                    }
                }
                Some(Token::LBracket) => {
                    self.next();
                    if matches!(self.peek(), Some(Token::Star)) {
                        self.next();
                        if !matches!(self.next(), Some(Token::RBracket)) {
                            return Err("Missing closing `]` in index expression.".to_owned());
                        }
                        self.incr_depth()?;
                        added_depth += 1;
                        expr = Expr::Wildcard(Box::new(expr));
                    } else {
                        let index = self.parse_expression()?;
                        if !matches!(self.next(), Some(Token::RBracket)) {
                            return Err("Missing closing `]` in index expression.".to_owned());
                        }
                        self.incr_depth()?;
                        added_depth += 1;
                        expr = Expr::Index {
                            object: Box::new(expr),
                            index: Box::new(index),
                        };
                    }
                }
                _ => break,
            }
        }
        for _ in 0..added_depth {
            self.decr_depth();
        }
        Ok(expr)
    }

    fn parse_call(&mut self) -> Result<Expr<'a>, String> {
        if let Some(Token::Ident(name)) = self.peek() {
            let name = *name;
            self.next();
            if matches!(self.peek(), Some(Token::LParen)) {
                self.next();
                let mut args = Vec::new();
                if !matches!(self.peek(), Some(Token::RParen)) {
                    loop {
                        args.push(self.parse_expression()?);
                        if matches!(self.peek(), Some(Token::Comma)) {
                            self.next();
                        } else {
                            break;
                        }
                    }
                }
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err(format!("Missing closing `)` in call to `{name}`."));
                }
                return Ok(Expr::Call { name, args });
            }
            return Ok(Expr::Context(name));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr<'a>, String> {
        match self.next() {
            Some(Token::Null) => Ok(Expr::Null),
            Some(Token::True) => Ok(Expr::Bool(true)),
            Some(Token::False) => Ok(Expr::Bool(false)),
            Some(Token::NumberLit(n)) => Ok(Expr::Number(*n)),
            Some(Token::StringLit(s)) => Ok(Expr::String(s.clone())),
            Some(Token::LParen) => {
                let inner = self.parse_expression()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err("Missing closing `)` in expression.".to_owned());
                }
                Ok(Expr::Group(Box::new(inner)))
            }
            Some(_) => Err("Unexpected token in GitHub Actions expression.".to_owned()),
            None => Err("Unexpected end of GitHub Actions expression.".to_owned()),
        }
    }
}

fn validate_single_expression(
    expr_src: &str,
    range: TextRange,
    allowed: AllowedMask,
    scope: &ExprScope<'_>,
    is_whole_value: bool,
    is_condition: bool,
    issues: &mut Vec<WorkflowIssue>,
) {
    if expr_src.is_empty() {
        issues.push(WorkflowIssue::new(
            range,
            "Empty GitHub Actions expression `${{ }}`.",
            "Provide an expression inside `${{ ... }}` or remove it.",
        ));
        return;
    }

    let ast = match parse_expression(expr_src) {
        Ok(ast) => ast,
        Err(message) => {
            issues.push(WorkflowIssue::new(
                range,
                message,
                "Fix the syntax of the GitHub Actions expression.",
            ));
            return;
        }
    };

    let mut checker = ExprChecker {
        range,
        allowed,
        scope,
        issues,
        safe_depth: 0,
    };
    let expr_type = checker.check(&ast);

    if is_condition {
        checker.check_string_literal_condition(&ast);
    }

    if is_whole_value && let Some(expected) = scope.expected_type {
        checker.check_expected_field_type(&expr_type, expected);
    }

    if scope.expects_scalar_template && (expr_type.is_object_like() || expr_type.is_array_like()) {
        let (kind_phrase, rendered) = if expr_type.is_object_like() {
            ("an object", "Object")
        } else {
            ("an array", "Array")
        };
        issues.push(WorkflowIssue::new(
            range,
            format!("Interpolating {kind_phrase} directly into a string renders as `{rendered}`."),
            "Access a scalar property or wrap the value in `toJSON(...)`.",
        ));
    }
}

/// Infers the static [`ExprType`] of a standalone `${{ ... }}` expression (used for typing
/// expression-valued matrix items such as `- ${{ github.retention_days }}`).
pub fn infer_standalone_expression_type(text: &str) -> ExprType {
    let Some(inner) = text
        .trim()
        .strip_prefix("${{")
        .and_then(|rest| rest.strip_suffix("}}"))
    else {
        return ExprType::Any;
    };
    let Ok(ast) = parse_expression(inner.trim()) else {
        return ExprType::Any;
    };
    let mut scratch_issues = Vec::new();
    let scope = ExprScope::default();
    let all_allowed = AllowedMask::GITHUB
        .union(AllowedMask::ENV)
        .union(AllowedMask::VARS)
        .union(AllowedMask::INPUTS)
        .union(AllowedMask::NEEDS)
        .union(AllowedMask::RUNNER)
        .union(AllowedMask::STRATEGY)
        .union(AllowedMask::SECRETS);
    let mut checker = ExprChecker {
        range: TextRange::default(),
        allowed: all_allowed,
        scope: &scope,
        issues: &mut scratch_issues,
        safe_depth: 1,
    };
    checker.check(&ast)
}

struct ExprChecker<'a> {
    range: TextRange,
    allowed: AllowedMask,
    scope: &'a ExprScope<'a>,
    issues: &'a mut Vec<WorkflowIssue>,
    /// Depth inside boolean/numeric-returning expressions where untrusted inputs cannot cause
    /// injection (for example `contains(github.event.issue.title, 'wip')`).
    safe_depth: usize,
}

impl ExprChecker<'_> {
    fn check(&mut self, expr: &Expr<'_>) -> ExprType {
        match expr {
            Expr::Null => ExprType::Null,
            Expr::Bool(_) => ExprType::Bool,
            Expr::Number(_) => ExprType::Number,
            Expr::String(_) => ExprType::String,
            Expr::Group(inner) => self.check(inner),
            Expr::Not(inner) => {
                self.safe_depth += 1;
                self.check(inner);
                self.safe_depth -= 1;
                ExprType::Bool
            }
            Expr::Binary { op, left, right } => {
                self.safe_depth += 1;
                let left_ty = self.check(left);
                let right_ty = self.check(right);
                self.safe_depth -= 1;

                if matches!(op, BinaryOp::Eq | BinaryOp::Neq)
                    && ((left_ty.is_object_like() && right_ty.is_object_like())
                        || (left_ty.is_array_like() && right_ty.is_array_like()))
                    && (left != right || matches!(left.as_ref(), Expr::Call { .. }))
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        "Comparing two objects or arrays checks reference identity, not content.",
                        "Compare specific fields or serialize both sides with `toJSON(...)`.",
                    ));
                }
                ExprType::Bool
            }
            Expr::Logical { op, args } => {
                if *op == LogicalOp::Or {
                    self.check_unsound_ternary(args);
                }
                let mut result: Option<ExprType> = None;
                for arg in args {
                    let ty = self.check(arg);
                    result = Some(match result {
                        Some(prev) => prev.merge(ty),
                        None => ty,
                    });
                }
                result.unwrap_or(ExprType::Any)
            }
            Expr::Call { name, args } => self.check_call(name, args),
            Expr::Context(_)
            | Expr::Dereference { .. }
            | Expr::Index { .. }
            | Expr::Wildcard(_) => self.check_access_chain(expr),
        }
    }

    fn check_unsound_ternary(&mut self, or_args: &[Expr<'_>]) {
        if or_args.len() < 2 {
            return;
        }
        if let Expr::Logical {
            op: LogicalOp::And,
            args: and_args,
        } = &or_args[0]
            && let Some(last) = and_args.last()
            && is_statically_falsy(last)
        {
            self.issues.push(WorkflowIssue::new(
                self.range,
                "This `a && b || c` ternary always falls through to the `||` branch because the middle value is falsy.",
                "Use `case(a, b, c)` instead, or ensure the truthy branch is non-empty and non-falsy.",
            ));
        }
    }

    fn check_call(&mut self, name: &str, args: &[Expr<'_>]) -> ExprType {
        let lower = name.to_ascii_lowercase_cow();
        let is_safe_return = matches!(
            lower.as_ref(),
            "contains" | "startswith" | "endswith" | "hashfiles"
        );
        if is_safe_return {
            self.safe_depth += 1;
        }
        let arg_types: Vec<ExprType> = args.iter().map(|arg| self.check(arg)).collect();
        if is_safe_return {
            self.safe_depth -= 1;
        }

        let builtin = BUILTIN_FUNCTIONS
            .iter()
            .find(|(builtin, ..)| *builtin == lower.as_ref())
            .map(|(_, min, max)| (*min, *max));
        let Some((min_args, max_args)) =
            builtin.or_else(|| self.allowed.extension_function_bounds(lower.as_ref()))
        else {
            let (message, advice) = if EXTENSION_FUNCTIONS.contains(&lower.as_ref()) {
                (
                    format!("Function `{name}()` is not available in this field."),
                    "Status functions such as `success()` only work in `if` conditions, and `hashFiles()` only in fields evaluated on the runner.",
                )
            } else {
                (
                    format!("Unknown GitHub Actions function `{name}`."),
                    "Check the spelling against GitHub Actions built-in functions.",
                )
            };
            self.issues
                .push(WorkflowIssue::new(self.range, message, advice));
            return ExprType::Any;
        };

        let arg_count = args.len();
        if lower == "case" && arg_count.is_multiple_of(2) {
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!(
                    "Function `{name}` expects an odd number of arguments, but received {arg_count}."
                ),
                "Pass condition and value pairs followed by a default value.",
            ));
            return ExprType::Any;
        }

        if arg_count < min_args || arg_count > max_args {
            let expected_msg = if max_args == min_args {
                format!("{min_args}")
            } else if max_args == usize::MAX {
                format!("at least {min_args}")
            } else {
                format!("{min_args}..={max_args}")
            };
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!(
                    "Function `{name}` expects {expected_msg} argument(s), but received {arg_count}."
                ),
                "Pass the required number of arguments to the function.",
            ));
            return ExprType::Any;
        }

        match lower.as_ref() {
            "format" => {
                if let Some(Expr::String(fmt_str)) = args.first() {
                    self.validate_format_string(fmt_str, arg_count - 1);
                }
                ExprType::String
            }
            "fromjson" => {
                if let Some(Expr::String(json_str)) = args.first() {
                    match serde_json::from_str::<serde_json::Value>(json_str) {
                        Ok(value) => json_value_to_type(&value),
                        Err(err) => {
                            self.issues.push(WorkflowIssue::new(
                                self.range,
                                format!("Invalid JSON passed to `fromJSON()`: {err}."),
                                "Fix the JSON syntax inside the string literal.",
                            ));
                            ExprType::Any
                        }
                    }
                } else {
                    ExprType::Any
                }
            }
            "tojson" | "join" | "hashfiles" => ExprType::String,
            "contains" | "startswith" | "endswith" | "always" | "success" | "failure"
            | "cancelled" => ExprType::Bool,
            "case" => {
                let mut ty: Option<ExprType> = None;
                for (i, arg_ty) in arg_types.into_iter().enumerate() {
                    if i % 2 == 1 || i + 1 == arg_count {
                        ty = Some(match ty {
                            Some(prev) => prev.merge(arg_ty),
                            None => arg_ty,
                        });
                    }
                }
                ty.unwrap_or(ExprType::Any)
            }
            _ => ExprType::Any,
        }
    }

    /// Validates `format()` placeholders and argument count, matching GitHub's `format_validator`.
    fn validate_format_string(&mut self, fmt_str: &str, num_args: usize) {
        let bytes = fmt_str.as_bytes();
        let mut i = 0;
        let mut max_index: Option<usize> = None;

        while i < bytes.len() {
            match bytes[i] {
                b'{' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                        i += 2;
                        continue;
                    }
                    let start = i + 1;
                    let Some(rel_end) = fmt_str[start..].find('}') else {
                        self.issues.push(WorkflowIssue::new(
                            self.range,
                            "Invalid `format()` string: unclosed `{` placeholder.",
                            "Close the placeholder with `}` or escape a literal brace as `{{`.",
                        ));
                        return;
                    };
                    let placeholder = &fmt_str[start..start + rel_end];
                    if placeholder.is_empty() || !placeholder.bytes().all(|b| b.is_ascii_digit()) {
                        self.issues.push(WorkflowIssue::new(
                            self.range,
                            format!("Invalid `format()` placeholder `{{{placeholder}}}`."),
                            "Use a zero-based integer index such as `{0}`, or escape literal braces as `{{` and `}}`.",
                        ));
                        return;
                    }
                    if let Ok(idx) = placeholder.parse::<usize>() {
                        max_index = Some(max_index.map_or(idx, |m| m.max(idx)));
                    }
                    i = start + rel_end + 1;
                }
                b'}' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                        i += 2;
                        continue;
                    }
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        "Invalid `format()` string: unescaped `}`.",
                        "Escape a literal closing brace as `}}`.",
                    ));
                    return;
                }
                _ => i += 1,
            }
        }

        if let Some(max_idx) = max_index
            && max_idx >= num_args
        {
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!(
                    "`format()` references placeholder `{{{max_idx}}}`, but only {num_args} replacement argument(s) were passed."
                ),
                "Pass enough arguments to `format()` or adjust the placeholder index.",
            ));
        }
    }

    fn check_access_chain<'e>(&mut self, expr: &'e Expr<'e>) -> ExprType {
        enum Step<'e> {
            Prop(&'e str),
            Index(&'e Expr<'e>),
            Wildcard,
        }

        let mut steps = Vec::new();
        let mut cursor = expr;
        loop {
            match cursor {
                Expr::Dereference { object, property } => {
                    steps.push(Step::Prop(property));
                    cursor = object;
                }
                Expr::Index { object, index } => {
                    steps.push(Step::Index(index));
                    cursor = object;
                }
                Expr::Wildcard(object) => {
                    steps.push(Step::Wildcard);
                    cursor = object;
                }
                _ => break,
            }
        }
        steps.reverse();

        let mut root_context: Option<&'e str> = None;
        let mut cur_type = match cursor {
            Expr::Context(name) => {
                root_context = Some(name);
                self.check_context_root(name)
            }
            other => self.check(other),
        };

        // Borrow path segments without cloning strings; wildcard/dynamic index uses `"*"`.
        let mut path: Vec<Cow<'e, str>> = Vec::with_capacity(steps.len() + 1);
        if let Some(root) = root_context {
            path.push(Cow::Borrowed(root));
        }

        for (idx, step) in steps.into_iter().enumerate() {
            let depth = idx + 1;
            match step {
                Step::Prop(prop) => {
                    let prop_lower = prop.to_ascii_lowercase_cow();
                    if root_context.is_some() {
                        path.push(Cow::Borrowed(prop));
                    }
                    if let Some(root) = root_context
                        && depth == 1
                    {
                        self.check_context_member(root, prop, prop_lower.as_ref());
                    }
                    cur_type = self.step_property(
                        cur_type,
                        prop,
                        prop_lower.as_ref(),
                        root_context,
                        depth,
                        &path,
                    );
                }
                Step::Index(index_expr) => {
                    let index_ty = self.check(index_expr);
                    if let Expr::String(lit) = index_expr {
                        let lit_lower = lit.to_ascii_lowercase_cow();
                        if root_context.is_some() {
                            path.push(Cow::Borrowed(lit.as_str()));
                        }
                        if let Some(root) = root_context
                            && depth == 1
                        {
                            self.check_context_member(root, lit, lit_lower.as_ref());
                        }
                        cur_type = self.step_property(
                            cur_type,
                            lit,
                            lit_lower.as_ref(),
                            root_context,
                            depth,
                            &path,
                        );
                    } else {
                        if root_context.is_some() {
                            path.push(Cow::Borrowed("*"));
                        }
                        cur_type = self.step_dynamic_index(cur_type, index_ty);
                    }
                }
                Step::Wildcard => {
                    if root_context.is_some() {
                        path.push(Cow::Borrowed("*"));
                    }
                    cur_type = self.step_wildcard(cur_type);
                }
            }
        }

        if root_context.is_some() {
            self.check_deep_context_path(&path);
            if self.scope.in_code_sink && self.safe_depth == 0 {
                self.check_injection_path(&path);
            }
        }

        cur_type
    }

    fn check_context_root(&mut self, root: &str) -> ExprType {
        let root_lower = root.to_ascii_lowercase_cow();
        if !KNOWN_CONTEXTS.contains(&root_lower.as_ref()) {
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!("Unknown GitHub Actions context `{root}`."),
                "Use a valid context such as `github`, `env`, `vars`, `secrets`, `needs`, `steps`, `matrix`, `runner`, or `inputs`.",
            ));
            return ExprType::Any;
        }
        let flag = AllowedMask::context_flag(root_lower.as_ref()).unwrap_or(AllowedMask::EMPTY);
        if !self.allowed.contains(flag) {
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!("Context `{root}` is not available in this field."),
                "Pass values through `env:` or a job output when a context is unavailable here.",
            ));
            return ExprType::Any;
        }

        match root_lower.as_ref() {
            "env" | "vars" | "secrets" => ExprType::OpenStringMap,
            "github" => ExprType::BuiltinGithub,
            "runner" => ExprType::BuiltinRunner,
            "strategy" => ExprType::BuiltinStrategy,
            "job" => ExprType::BuiltinJob,
            "steps" => ExprType::BuiltinSteps,
            "needs" | "jobs" => ExprType::BuiltinNeedsOrJobs,
            "matrix" => {
                if !self.scope.matrix_is_dynamic && self.scope.matrix_types.is_some() {
                    ExprType::MatrixContext
                } else {
                    ExprType::AnyObject
                }
            }
            "inputs" => {
                if self.scope.inputs_closed && self.scope.workflow_inputs.is_some() {
                    ExprType::InputsContext
                } else {
                    ExprType::AnyObject
                }
            }
            _ => ExprType::Any,
        }
    }

    fn check_context_member(&mut self, root: &str, member: &str, member_lower: &str) {
        let root_lower = root.to_ascii_lowercase_cow();
        match root_lower.as_ref() {
            "needs" => {
                if let Some(job_needs) = self.scope.job_needs
                    && !job_needs.contains(member_lower)
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expression references `needs.{member}`, but job `{member}` is not listed in this job's `needs`."
                        ),
                        format!("Add `{member}` to the job's `needs` field or fix the job ID."),
                    ));
                }
            }
            "jobs" => {
                if let Some(all_jobs) = self.scope.all_jobs
                    && !all_jobs.contains(member_lower)
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expression references `jobs.{member}`, but no job `{member}` is defined in this workflow."
                        ),
                        "Use the ID of a job defined under `jobs`.",
                    ));
                }
            }
            "steps" => {
                if let Some(steps) = self.scope.available_steps
                    && !steps.contains(member_lower)
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expression references `steps.{member}`, but no preceding step in this job has `id: {member}`."
                        ),
                        format!("Define `id: {member}` on an earlier step or fix the step ID."),
                    ));
                }
            }
            "matrix" => {
                if !self.scope.matrix_is_dynamic
                    && let Some(types) = self.scope.matrix_types
                    && !types.contains_key(member_lower)
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expression references `matrix.{member}`, which is not defined in `strategy.matrix`."
                        ),
                        format!(
                            "Define `{member}` in `strategy.matrix` (or `include`) or fix the property name."
                        ),
                    ));
                }
            }
            "inputs" => {
                if self.scope.inputs_closed
                    && let Some(inputs) = self.scope.workflow_inputs
                    && !inputs.contains_key(member_lower)
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expression references `inputs.{member}`, which is not declared in `on.workflow_dispatch.inputs` or `on.workflow_call.inputs`."
                        ),
                        format!("Declare `{member}` under workflow inputs or fix the input name."),
                    ));
                }
            }
            "secrets" => {
                if let Some(declared) = self.scope.workflow_call_secrets
                    && member_lower != "github_token"
                    && !declared.contains(member_lower)
                {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expression references `secrets.{member}`, which is not declared in `on.workflow_call.secrets`."
                        ),
                        format!(
                            "Declare `{member}` under `on.workflow_call.secrets` or fix the secret name."
                        ),
                    ));
                }
            }
            _ => {}
        }
    }

    fn step_property(
        &mut self,
        current: ExprType,
        prop: &str,
        prop_lower: &str,
        root_context: Option<&str>,
        depth: usize,
        path: &[Cow<'_, str>],
    ) -> ExprType {
        match current {
            ExprType::Any => ExprType::Any,
            ExprType::OpenStringMap => ExprType::String,
            ExprType::AnyObject => ExprType::Any,
            ExprType::BuiltinSteps => ExprType::BuiltinStepEntry,
            ExprType::BuiltinNeedsOrJobs => ExprType::BuiltinJobEntry,
            ExprType::BuiltinGithub => GITHUB_PROPERTIES
                .iter()
                .find(|(k, _)| *k == prop_lower)
                .map_or(ExprType::Any, |(_, kind)| kind.to_type()),
            ExprType::BuiltinRunner => {
                if RUNNER_PROPERTIES.contains(&prop_lower) {
                    ExprType::String
                } else {
                    self.report_missing_property(prop, path);
                    ExprType::Any
                }
            }
            ExprType::BuiltinStrategy => {
                if let Some((_, kind)) = STRATEGY_PROPERTIES.iter().find(|(k, _)| *k == prop_lower)
                {
                    kind.to_type()
                } else {
                    self.report_missing_property(prop, path);
                    ExprType::Any
                }
            }
            ExprType::BuiltinJob => {
                if let Some((_, kind)) = JOB_PROPERTIES.iter().find(|(k, _)| *k == prop_lower) {
                    kind.to_type()
                } else {
                    self.report_missing_property(prop, path);
                    ExprType::Any
                }
            }
            ExprType::BuiltinStepEntry => match prop_lower {
                "outputs" => ExprType::OpenStringMap,
                "outcome" | "conclusion" => ExprType::String,
                _ => {
                    self.report_missing_property(prop, path);
                    ExprType::Any
                }
            },
            ExprType::BuiltinJobEntry => match prop_lower {
                "outputs" => ExprType::OpenStringMap,
                "result" => ExprType::String,
                _ => {
                    self.report_missing_property(prop, path);
                    ExprType::Any
                }
            },
            ExprType::MatrixContext => self
                .scope
                .matrix_types
                .and_then(|map| map.get(prop_lower))
                .cloned()
                .unwrap_or(ExprType::Any),
            ExprType::InputsContext => self
                .scope
                .workflow_inputs
                .and_then(|map| map.get(prop_lower))
                .cloned()
                .unwrap_or(ExprType::Any),
            ExprType::Null | ExprType::Bool | ExprType::Number | ExprType::String => {
                self.issues.push(WorkflowIssue::new(
                    self.range,
                    format!(
                        "Cannot access property `{prop}` on a {} value.",
                        current.type_label()
                    ),
                    "Check the expression path; scalar values have no properties.",
                ));
                ExprType::Any
            }
            ExprType::Array(_) => {
                self.issues.push(WorkflowIssue::new(
                    self.range,
                    format!("Cannot access property `{prop}` on an array."),
                    "Use a numeric index (`[0]`) or wildcard (`.*`) to access array elements.",
                ));
                ExprType::Any
            }
            ExprType::FilteredArray(elem) => {
                let mapped = match *elem {
                    ExprType::Object(shape) => shape
                        .fields
                        .get(prop_lower)
                        .cloned()
                        .or_else(|| shape.rest.map(|r| *r))
                        .unwrap_or(ExprType::Any),
                    ExprType::BuiltinStepEntry => match prop_lower {
                        "outputs" => ExprType::OpenStringMap,
                        "outcome" | "conclusion" => ExprType::String,
                        _ => ExprType::Any,
                    },
                    ExprType::BuiltinJobEntry => match prop_lower {
                        "outputs" => ExprType::OpenStringMap,
                        "result" => ExprType::String,
                        _ => ExprType::Any,
                    },
                    _ => ExprType::Any,
                };
                ExprType::FilteredArray(Box::new(mapped))
            }
            ExprType::Object(shape) => {
                if let Some(field_ty) = shape.fields.get(prop_lower) {
                    return field_ty.clone();
                }
                if let Some(rest) = shape.rest {
                    return *rest;
                }
                let already_checked = depth == 1
                    && root_context.is_some_and(|r| {
                        r.eq_ignore_ascii_case("matrix") || r.eq_ignore_ascii_case("inputs")
                    });
                if !already_checked {
                    self.report_missing_property(prop, path);
                }
                ExprType::Any
            }
        }
    }

    fn report_missing_property(&mut self, prop: &str, path: &[Cow<'_, str>]) {
        let owner = if path.len() >= 2 {
            path[..path.len() - 1]
                .iter()
                .map(Cow::as_ref)
                .collect::<Vec<_>>()
                .join(".")
        } else {
            "object".to_owned()
        };
        self.issues.push(WorkflowIssue::new(
            self.range,
            format!("Property `{prop}` does not exist on `{owner}`."),
            "Check the property spelling against GitHub Actions context documentation.",
        ));
    }

    fn step_dynamic_index(&mut self, current: ExprType, index_ty: ExprType) -> ExprType {
        match current {
            ExprType::Any => ExprType::Any,
            ExprType::Array(elem) | ExprType::FilteredArray(elem) => *elem,
            ty if ty.is_object_like() => {
                if matches!(index_ty, ExprType::Bool | ExprType::Number | ExprType::Null) {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Object property index must be a string, but got {}.",
                            index_ty.type_label()
                        ),
                        "Pass a string key when indexing an object.",
                    ));
                }
                match ty {
                    ExprType::OpenStringMap | ExprType::BuiltinRunner => ExprType::String,
                    ExprType::BuiltinSteps => ExprType::BuiltinStepEntry,
                    ExprType::BuiltinNeedsOrJobs => ExprType::BuiltinJobEntry,
                    ExprType::Object(shape) => {
                        let mut merged: Option<ExprType> = shape.rest.map(|r| *r);
                        for v in shape.fields.into_values() {
                            merged = Some(match merged {
                                Some(prev) => prev.merge(v),
                                None => v,
                            });
                        }
                        merged.unwrap_or(ExprType::Any)
                    }
                    _ => ExprType::Any,
                }
            }
            ExprType::Null | ExprType::Bool | ExprType::Number | ExprType::String => {
                self.issues.push(WorkflowIssue::new(
                    self.range,
                    format!("Cannot index into a {} value.", current.type_label()),
                    "Indexing is only valid on objects and arrays.",
                ));
                ExprType::Any
            }
            _ => ExprType::Any,
        }
    }

    fn step_wildcard(&self, current: ExprType) -> ExprType {
        match current {
            ExprType::Array(elem) | ExprType::FilteredArray(elem) => ExprType::FilteredArray(elem),
            ExprType::OpenStringMap | ExprType::BuiltinRunner => {
                ExprType::FilteredArray(Box::new(ExprType::String))
            }
            ExprType::BuiltinSteps => ExprType::FilteredArray(Box::new(ExprType::BuiltinStepEntry)),
            ExprType::BuiltinNeedsOrJobs => {
                ExprType::FilteredArray(Box::new(ExprType::BuiltinJobEntry))
            }
            ExprType::Object(shape) => {
                let mut merged: Option<ExprType> = shape.rest.map(|r| *r);
                for v in shape.fields.into_values() {
                    merged = Some(match merged {
                        Some(prev) => prev.merge(v),
                        None => v,
                    });
                }
                ExprType::FilteredArray(Box::new(merged.unwrap_or(ExprType::Any)))
            }
            _ => ExprType::FilteredArray(Box::new(ExprType::Any)),
        }
    }

    /// Validates deeper context paths such as `jobs.<id>.outputs.<out>` and `needs.<id>.outputs.<out>`.
    fn check_deep_context_path(&mut self, path: &[Cow<'_, str>]) {
        if path.len() < 4 {
            return;
        }
        let root = path[0].as_ref();
        if !(root.eq_ignore_ascii_case("jobs") || root.eq_ignore_ascii_case("needs")) {
            return;
        }
        if !path[2].eq_ignore_ascii_case("outputs") || path[1] == "*" || path[3] == "*" {
            return;
        }
        if let Some(job_outputs) = self.scope.job_outputs
            && let Some(Some(declared_outputs)) =
                job_outputs.get(path[1].to_ascii_lowercase_cow().as_ref())
            && !declared_outputs.contains(path[3].to_ascii_lowercase_cow().as_ref())
        {
            let job_name = path[1].as_ref();
            let out_name = path[3].as_ref();
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!("Output `{out_name}` is not defined in `jobs.{job_name}.outputs`."),
                format!(
                    "Declare `{out_name}` under `jobs.{job_name}.outputs` or fix the output name."
                ),
            ));
        }
    }

    fn check_injection_path(&mut self, path: &[Cow<'_, str>]) {
        let Some(root) = path.first() else {
            return;
        };
        if root.eq_ignore_ascii_case("github") {
            let mut joined = String::with_capacity(48);
            for (i, part) in path.iter().enumerate() {
                if i > 0 {
                    joined.push('.');
                }
                joined.push_str(part.to_ascii_lowercase_cow().as_ref());
            }
            if UNTRUSTED_INJECTION_PATHS.iter().any(|untrusted| {
                joined == *untrusted
                    || joined
                        .strip_prefix(untrusted)
                        .is_some_and(|rest| rest.starts_with('.'))
            }) {
                let display = path.iter().map(Cow::as_ref).collect::<Vec<_>>().join(".");
                self.issues.push(WorkflowIssue::new(
                    self.range,
                    format!(
                        "Untrusted expression `{display}` is interpolated directly into a script, which allows code or shell injection."
                    ),
                    "Assign the expression to a step `env:` variable and read that environment variable instead.",
                ));
            }
            return;
        }

        if self.scope.in_run_script
            && root.eq_ignore_ascii_case("secrets")
            && let Some(secret_name) = path.get(1)
            && !secret_name.eq_ignore_ascii_case("github_token")
        {
            let display = path.iter().map(Cow::as_ref).collect::<Vec<_>>().join(".");
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!("Secret `{display}` is interpolated directly into a `run` script."),
                "Pass the secret via step `env:` and reference the environment variable instead.",
            ));
        }
    }

    /// Flags non-empty quoted string literals in `if:` conditions (such as `if: "'false'"`),
    /// because every non-empty string evaluates to truthy in GitHub Actions.
    fn check_string_literal_condition(&mut self, ast: &Expr<'_>) {
        if let Expr::String(s) = ast
            && !s.is_empty()
        {
            self.issues.push(WorkflowIssue::new(
                self.range,
                format!(
                    "String literal `'{s}'` in `if` condition is always truthy (even `'false'` or `'0'`)."
                ),
                "Use an unquoted boolean expression instead of a string literal.",
            ));
        }
    }

    fn check_expected_field_type(&mut self, actual: &ExprType, expected: ExpectedFieldType) {
        match expected {
            ExpectedFieldType::Number => {
                if !matches!(actual, ExprType::Any | ExprType::Number) {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expected a number expression here, but expression evaluates to {}.",
                            actual.type_label()
                        ),
                        "Provide a numeric value or convert it with `fromJSON(...)`.",
                    ));
                }
            }
            ExpectedFieldType::Bool => {
                if !matches!(actual, ExprType::Any | ExprType::Bool) {
                    self.issues.push(WorkflowIssue::new(
                        self.range,
                        format!(
                            "Expected a boolean expression here, but expression evaluates to {}.",
                            actual.type_label()
                        ),
                        "Provide a boolean expression.",
                    ));
                }
            }
            ExpectedFieldType::RunsOn => {
                if let ExprType::Object(shape) = actual {
                    for key in shape.fields.keys() {
                        if key != "group" && key != "labels" {
                            self.issues.push(WorkflowIssue::new(
                                self.range,
                                format!("`runs-on` object has unknown property `{key}`."),
                                "A `runs-on` mapping only accepts `group` and `labels`. Use a runner string or list instead.",
                            ));
                        }
                    }
                }
            }
        }
    }
}

fn is_statically_falsy(expr: &Expr<'_>) -> bool {
    match expr {
        Expr::Null => true,
        Expr::Bool(b) => !*b,
        Expr::Number(n) => *n == 0.0 || n.is_nan(),
        Expr::String(s) => s.is_empty(),
        Expr::Group(inner) => is_statically_falsy(inner),
        _ => false,
    }
}

fn json_value_to_type(value: &serde_json::Value) -> ExprType {
    match value {
        serde_json::Value::Null => ExprType::Null,
        serde_json::Value::Bool(_) => ExprType::Bool,
        serde_json::Value::Number(_) => ExprType::Number,
        serde_json::Value::String(_) => ExprType::String,
        serde_json::Value::Array(items) => {
            let elem = items
                .iter()
                .map(json_value_to_type)
                .reduce(ExprType::merge)
                .unwrap_or(ExprType::Any);
            ExprType::Array(Box::new(elem))
        }
        serde_json::Value::Object(map) => {
            let fields = map
                .iter()
                .map(|(k, v)| {
                    (
                        k.to_ascii_lowercase_cow().into_owned(),
                        json_value_to_type(v),
                    )
                })
                .collect();
            ExprType::Object(ObjectShape::closed(fields))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_number_literals() {
        for valid in [
            "1",
            ".5",
            "0.5",
            "-1",
            "+1",
            "-.5",
            "0",
            "-0.0",
            "0x0",
            "0xfF",
            "0o77",
            "0b1010",
            "1e1",
            "1E+1",
            "1e-1",
            "Infinity",
            "+Infinity",
            "-Infinity",
            "NaN",
        ] {
            assert!(
                parse_expression(valid).is_ok(),
                "expected valid number `{valid}`"
            );
        }

        for invalid in ["0x01p2", "-Inf", "-0xFF", "0xFZ", "0o89", "1e", "1.2.3"] {
            assert!(
                parse_expression(invalid).is_err(),
                "expected invalid number `{invalid}`"
            );
        }
    }

    #[test]
    fn parses_keywords_wildcards_and_rejects_literal_indexing() {
        assert!(parse_expression("foo.true && foo.false && foo.null && foo.NaN").is_ok());
        assert!(parse_expression("a.*.b[*].c['d']").is_ok());
        assert!(parse_expression("case(true, 'a', false, 'b', 'c')").is_ok());
        assert!(parse_expression("'foo'.bar").is_err());
        assert!(parse_expression("123[0]").is_err());
        assert!(parse_expression("true.x").is_err());
        assert!(parse_expression("1 == 2 3").is_err());
        assert!(parse_expression("github.()").is_err());
        assert!(parse_expression("'unterminated").is_err());
        assert!(parse_expression("..github/workflow.md").is_err());
    }

    #[test]
    fn enforces_max_parser_depth() {
        let deep = format!("{}true{}", "(".repeat(55), ")".repeat(55));
        assert!(parse_expression(&deep).is_err());
    }

    #[test]
    fn validates_format_and_fromjson_and_unsound_ternary() {
        let allowed = AllowedMask::GITHUB.union(AllowedMask::MATRIX);
        let scope = ExprScope::default();
        let range = TextRange::default();

        let mut issues = Vec::new();
        validate_embedded_expressions(
            "${{ format('{0} {1}', 'only-one') }}",
            range,
            allowed,
            &scope,
            &mut issues,
        );
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("placeholder `{1}`"));

        issues.clear();
        validate_embedded_expressions(
            "${{ format('bad {abc}', 'x') }}",
            range,
            allowed,
            &scope,
            &mut issues,
        );
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("Invalid `format()`"));

        issues.clear();
        validate_embedded_expressions(
            "${{ fromJSON('{not valid}') }}",
            range,
            allowed,
            &scope,
            &mut issues,
        );
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("Invalid JSON"));

        issues.clear();
        validate_embedded_expressions(
            "${{ github.ref == 'main' && '' || 'fallback' }}",
            range,
            allowed,
            &scope,
            &mut issues,
        );
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("always falls through"));
    }

    #[test]
    fn catches_bracket_indexed_injection_and_allows_safe_boolean_calls() {
        let allowed = AllowedMask::GITHUB;
        let scope = ExprScope {
            in_code_sink: true,
            in_run_script: true,
            ..ExprScope::default()
        };
        let range = TextRange::default();

        let mut issues = Vec::new();
        validate_embedded_expressions(
            "echo ${{ github['event']['issue']['title'] }}",
            range,
            allowed,
            &scope,
            &mut issues,
        );
        assert_eq!(issues.len(), 1);
        assert!(issues[0].message.contains("Untrusted expression"));

        issues.clear();
        validate_embedded_expressions(
            "echo ${{ contains(github.event.issue.title, 'wip') }}",
            range,
            allowed,
            &scope,
            &mut issues,
        );
        assert!(
            issues.is_empty(),
            "safe boolean call should not be flagged: {issues:#?}"
        );
    }

    #[test]
    #[ignore = "runs against external actions/expressions conformance testdata"]
    fn eval_github_expression_conformance() {
        let Ok(dir) = std::env::var("GHA_EXPR_TESTDATA_DIR") else {
            return;
        };
        let mut total = 0usize;
        let mut failures = Vec::new();
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        entries.sort();

        for path in entries {
            let file_name = path.file_name().unwrap().to_string_lossy().into_owned();
            let content = std::fs::read_to_string(&path).unwrap();
            let groups: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(&content).unwrap();
            for (group, cases) in groups {
                let Some(cases) = cases.as_array() else {
                    continue;
                };
                for case in cases {
                    let Some(expr) = case.get("expr").and_then(serde_json::Value::as_str) else {
                        continue;
                    };
                    if expr.trim().is_empty() {
                        continue;
                    }
                    total += 1;
                    let err_kind = case
                        .get("err")
                        .and_then(|e| e.get("kind"))
                        .and_then(serde_json::Value::as_str);
                    let err_val = case
                        .get("err")
                        .and_then(|e| e.get("value"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    let is_semantic_err = err_kind == Some("parsing")
                        && (err_val.starts_with("Unrecognized function")
                            || err_val.starts_with("Unrecognized named-value")
                            || err_val.starts_with("Invalid number of parameters")
                            || err_val.starts_with("Even number of parameters")
                            || err_val.starts_with("Too few parameters")
                            || err_val.starts_with("Too many parameters")
                            || err_val.starts_with("Function "));
                    let is_syntax_err = matches!(err_kind, Some("lexing"))
                        || (err_kind == Some("parsing") && !is_semantic_err);

                    let parsed = parse_expression(expr);
                    if is_syntax_err && parsed.is_ok() {
                        failures.push(format!(
                            "{file_name}::{group}: expected syntax error for `{expr}` (err={err_val}), but parsed Ok"
                        ));
                    } else if !is_syntax_err
                        && !is_semantic_err
                        && let Err(e) = parsed
                    {
                        failures.push(format!(
                            "{file_name}::{group}: expected valid syntax for `{expr}`, got Err({e})"
                        ));
                    }
                }
            }
        }
        eprintln!(
            "Expression conformance: tested {total} cases, {} failures",
            failures.len()
        );
        assert!(
            failures.is_empty(),
            "conformance failures:\n{}",
            failures.join("\n")
        );
    }
}
