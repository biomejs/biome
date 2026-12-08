//! Semantic workflow checks that the template schema cannot express: triggers and event filters,
//! cron intervals, concurrency deadlocks, the job dependency graph, matrix consistency and type
//! inference, runner label compatibility, step scoping (`parallel` blocks and background steps),
//! `uses` reference formats, security sinks, and expression validation against static types and
//! job/step scope.

use std::rc::Rc;
use std::slice;

use biome_rowan::TextRange;
use biome_string_case::StrLikeExtension;
use rustc_hash::{FxHashMap, FxHashSet};

use super::WorkflowIssue;
use super::cron::validate_cron_expression;
use super::expressions::{
    ExpectedFieldType, ExprScope, ExprType, ObjectShape, infer_standalone_expression_type,
    validate_embedded_expressions, validate_if_expression,
};
use super::runners::{RunnerOs, validate_runs_on};
use super::spanned::{NodeKind, SpannedKey, SpannedNode};
use super::template_schema::{ExpressionSite, PathSegment};

/// IDs must be shorter than this, as GitHub's workflow parser requires.
const MAX_ID_LENGTH: usize = 100;
/// Maximum number of inputs GitHub allows on `workflow_dispatch`.
const MAX_WORKFLOW_DISPATCH_INPUTS: usize = 25;

const BUILTIN_SHELLS: &[&str] = &["bash", "cmd", "powershell", "pwsh", "python", "sh"];

const DEPRECATED_COMMANDS: &[(&str, &str)] = &[
    ("::set-output", "Write to `$GITHUB_OUTPUT` instead."),
    ("::save-state", "Write to `$GITHUB_STATE` instead."),
    ("::set-env", "Write to `$GITHUB_ENV` instead."),
    ("::add-path", "Write to `$GITHUB_PATH` instead."),
];

/// Triggers that execute in the context of the target repository while exposing attacker-controlled
/// pull request or comment data.
const UNTRUSTED_TRIGGERS: &[&str] = &["pull_request_target", "workflow_run", "issue_comment"];

/// Action inputs that evaluate their string value as executable code (CodeQL + zizmor sink list).
const CODE_EXECUTION_ACTION_SINKS: &[(&str, &[&str])] = &[
    ("actions/github-script", &["script"]),
    ("amadevus/pwsh-script", &["script"]),
    ("jannekem/run-python-script-action", &["script"]),
    ("cardinalby/js-eval-action", &["expression"]),
    ("addnab/docker-run-action", &["run", "options"]),
];

/// Stack-allocated step position: `(top_level_step_index, optional_parallel_child_index)`.
type StepPos = (usize, Option<usize>);

pub fn validate(root: &SpannedNode, sites: &[ExpressionSite<'_>], issues: &mut Vec<WorkflowIssue>) {
    let Some(root_entries) = root.as_map() else {
        return;
    };

    let trigger_info = match root_entries.iter().find(|(k, _)| k.text.text() == "on") {
        Some((on_key, on_node)) => validate_triggers(on_key.range, on_node, issues),
        None => TriggerInfo::default(),
    };

    if let Some(shell) = get(root_entries, "defaults")
        .and_then(SpannedNode::as_map)
        .and_then(|d| get(d, "run"))
        .and_then(SpannedNode::as_map)
        .and_then(|r| get(r, "shell"))
    {
        validate_shell(shell, issues);
    }

    let workflow_concurrency = get(root_entries, "concurrency");
    if let Some(conc) = workflow_concurrency {
        validate_concurrency_options(conc, issues);
    }
    let workflow_conc_group = workflow_concurrency.and_then(static_concurrency_group);

    if trigger_info.has_untrusted_trigger
        && let Some(cache_mode) = get(root_entries, "cache-mode")
    {
        check_untrusted_cache_mode(cache_mode, issues);
    }

    let mut jobs: FxHashMap<&str, JobScope> = FxHashMap::default();
    let mut all_job_ids: FxHashSet<String> = FxHashSet::default();
    let mut job_outputs: FxHashMap<String, Option<FxHashSet<String>>> = FxHashMap::default();

    let jobs_entry = root_entries
        .iter()
        .find(|(key, _)| key.text.text() == "jobs");
    if let Some((jobs_key, jobs_node)) = jobs_entry
        && let Some(job_entries) = jobs_node.as_map()
    {
        validate_job_graph(job_entries, jobs_key.range, issues);
        for (job_key, job_node) in job_entries {
            let id_lower = job_key.text.text().to_ascii_lowercase_cow().into_owned();
            all_job_ids.insert(id_lower.clone());
            if let Some(entries) = job_node.as_map() {
                job_outputs.insert(id_lower, collect_job_outputs(entries));
                jobs.insert(
                    job_key.text.text(),
                    JobScope::new(
                        job_key.text.text(),
                        entries,
                        workflow_conc_group,
                        trigger_info.has_untrusted_trigger,
                        issues,
                    ),
                );
            }
        }
    }

    for site in sites {
        if let [
            PathSegment::Key("on"),
            PathSegment::Key("workflow_call"),
            PathSegment::Key("inputs"),
            PathSegment::Key(input_name),
            PathSegment::Key("default"),
        ] = site.path.as_slice()
        {
            let lower_name = input_name.to_ascii_lowercase_cow();
            let prior = trigger_info
                .workflow_call_prior_inputs
                .get(lower_name.as_ref());
            let expected_type = trigger_info
                .workflow_call_input_expected_types
                .get(lower_name.as_ref())
                .copied()
                .flatten();
            let scope = ExprScope {
                workflow_inputs: prior,
                inputs_closed: true,
                expected_type,
                ..ExprScope::default()
            };
            validate_embedded_expressions(site.text, site.range, site.allowed, &scope, issues);
            continue;
        }

        let (job, step_position) = site_location(&site.path);
        let job_scope = job.and_then(|job| jobs.get(job));
        let in_run_script =
            step_position.is_some() && matches!(site.path.last(), Some(PathSegment::Key("run")));
        let in_action_code_sink = job_scope.zip(step_position).is_some_and(|(scope, pos)| {
            let Some(sinks) = scope.step_code_sinks.get(&pos) else {
                return false;
            };
            matches!(
                site.path.as_slice(),
                [.., PathSegment::Key("with"), PathSegment::Key(input)]
                    if sinks.iter().any(|sink| sink.eq_ignore_ascii_case(input))
            )
        });

        let expected_type = expected_type_for_path(&site.path);
        let scope = ExprScope {
            job_needs: job_scope.map(|scope| &scope.needs),
            job_outputs: Some(&job_outputs),
            all_jobs: Some(&all_job_ids),
            available_steps: job_scope
                .zip(step_position)
                .and_then(|(scope, pos)| scope.available_steps.get(&pos))
                .map(Rc::as_ref),
            matrix_types: job_scope.and_then(|scope| scope.matrix_types.as_ref()),
            matrix_is_dynamic: job_scope.is_some_and(|scope| scope.matrix_is_dynamic),
            workflow_inputs: Some(&trigger_info.workflow_inputs),
            inputs_closed: true,
            workflow_call_secrets: trigger_info.workflow_call_only_secrets.as_ref(),
            in_code_sink: in_run_script || in_action_code_sink,
            in_run_script,
            expects_scalar_template: in_run_script,
            expected_type,
        };
        if site.is_condition {
            validate_if_expression(site.text, site.range, site.allowed, &scope, issues);
        } else {
            validate_embedded_expressions(site.text, site.range, site.allowed, &scope, issues);
        }
    }
}

fn expected_type_for_path(path: &[PathSegment<'_>]) -> Option<ExpectedFieldType> {
    match path.last() {
        Some(PathSegment::Key("timeout-minutes" | "cancel-timeout-minutes" | "max-parallel")) => {
            Some(ExpectedFieldType::Number)
        }
        Some(PathSegment::Key("runs-on")) => Some(ExpectedFieldType::RunsOn),
        _ => None,
    }
}

/// Returns the value of `key` in a mapping.
fn get<'a>(entries: &'a [(SpannedKey, SpannedNode)], key: &str) -> Option<&'a SpannedNode> {
    entries
        .iter()
        .find_map(|(entry_key, value)| (entry_key.text.text() == key).then_some(value))
}

/// Returns the key and value of `key` in a mapping.
fn get_entry<'a>(
    entries: &'a [(SpannedKey, SpannedNode)],
    key: &str,
) -> Option<(&'a SpannedKey, &'a SpannedNode)> {
    entries
        .iter()
        .find(|(entry_key, _)| entry_key.text.text() == key)
        .map(|(k, v)| (k, v))
}

/// Returns the job ID and stack-allocated step position of an expression path such as
/// `jobs.build.steps[2].parallel[0].run`, where the step position is `(2, Some(0))`.
fn site_location<'a>(path: &[PathSegment<'a>]) -> (Option<&'a str>, Option<StepPos>) {
    let [PathSegment::Key("jobs"), PathSegment::Key(job), rest @ ..] = path else {
        return (None, None);
    };
    let pos = match rest {
        [
            PathSegment::Key("steps"),
            PathSegment::Index(step),
            PathSegment::Key("parallel"),
            PathSegment::Index(inner),
            ..,
        ] => Some((*step, Some(*inner))),
        [PathSegment::Key("steps"), PathSegment::Index(step), ..] => Some((*step, None)),
        _ => None,
    };
    (Some(job), pos)
}

#[derive(Default)]
struct TriggerInfo {
    workflow_inputs: FxHashMap<String, ExprType>,
    /// For each `workflow_call` input (lowercase), the map of inputs declared before it.
    workflow_call_prior_inputs: FxHashMap<String, FxHashMap<String, ExprType>>,
    /// For each `workflow_call` input (lowercase), the expected type of its `default:` expression.
    workflow_call_input_expected_types: FxHashMap<String, Option<ExpectedFieldType>>,
    /// Declared `workflow_call.secrets` (lowercase) when `workflow_call` is the sole trigger and
    /// explicitly declares a `secrets:` mapping.
    workflow_call_only_secrets: Option<FxHashSet<String>>,
    has_untrusted_trigger: bool,
}

fn validate_triggers(
    on_key_range: TextRange,
    on: &SpannedNode,
    issues: &mut Vec<WorkflowIssue>,
) -> TriggerInfo {
    let mut info = TriggerInfo::default();
    match &on.kind {
        NodeKind::Str(event) => {
            let name = event.text();
            if name == "schedule" {
                issues.push(WorkflowIssue::new(
                    on.range,
                    "The `schedule` trigger requires a list of `cron` entries.",
                    "Write `on: { schedule: [{ cron: '0 0 * * *' }] }`.",
                ));
            }
            if UNTRUSTED_TRIGGERS.contains(&name) {
                info.has_untrusted_trigger = true;
            }
        }
        NodeKind::Seq(events) => {
            if events.is_empty() {
                issues.push(WorkflowIssue::new(
                    on.range,
                    "The workflow declares no triggers in `on`.",
                    "Add at least one event trigger such as `push` or `pull_request`.",
                ));
                return info;
            }
            for item in events {
                if let Some(name) = item.as_str() {
                    if name == "schedule" {
                        issues.push(WorkflowIssue::new(
                            item.range,
                            "The `schedule` trigger requires a list of `cron` entries.",
                            "Configure `schedule` in a mapping with `- cron: '...'`.",
                        ));
                    }
                    if UNTRUSTED_TRIGGERS.contains(&name) {
                        info.has_untrusted_trigger = true;
                    }
                }
            }
        }
        NodeKind::Map(events) => {
            if events.is_empty() {
                issues.push(WorkflowIssue::new(
                    on_key_range,
                    "The workflow declares no triggers in `on`.",
                    "Add at least one event trigger such as `push` or `pull_request`.",
                ));
                return info;
            }
            let only_workflow_call =
                events.len() == 1 && events[0].0.text.text() == "workflow_call";
            for (event_key, config) in events {
                let name = event_key.text.text();
                if UNTRUSTED_TRIGGERS.contains(&name) {
                    info.has_untrusted_trigger = true;
                }
                match name {
                    "schedule" => validate_schedule_event(event_key.range, config, issues),
                    "workflow_dispatch" => {
                        validate_workflow_dispatch(config, &mut info.workflow_inputs, issues);
                    }
                    "workflow_call" => {
                        validate_workflow_call(config, only_workflow_call, &mut info, issues);
                    }
                    "image_version" => validate_image_version(config, issues),
                    _ => validate_webhook_filters(name, config, issues),
                }
            }
        }
        _ => {}
    }
    info
}

fn validate_schedule_event(
    key_range: TextRange,
    config: &SpannedNode,
    issues: &mut Vec<WorkflowIssue>,
) {
    let Some(schedules) = config.as_seq() else {
        if config.is_null() {
            issues.push(WorkflowIssue::new(
                key_range,
                "The `schedule` trigger has no cron entries.",
                "Add at least one `- cron: '...'` entry under `schedule`.",
            ));
        }
        return;
    };
    if schedules.is_empty() {
        issues.push(WorkflowIssue::new(
            config.range,
            "The `schedule` trigger has no cron entries.",
            "Add at least one `- cron: '...'` entry under `schedule`.",
        ));
        return;
    }
    for schedule in schedules {
        if let Some(cron) = schedule.as_map().and_then(|entry| get(entry, "cron"))
            && let Some(expression) = cron.as_str()
        {
            validate_cron_expression(expression, cron.range, issues);
        }
    }
}

fn validate_webhook_filters(
    event_name: &str,
    config: &SpannedNode,
    issues: &mut Vec<WorkflowIssue>,
) {
    let Some(entries) = config.as_map() else {
        return;
    };
    for (include_key, ignore_key) in [
        ("branches", "branches-ignore"),
        ("tags", "tags-ignore"),
        ("paths", "paths-ignore"),
    ] {
        if get(entries, include_key).is_some()
            && let Some((ignore, _)) = get_entry(entries, ignore_key)
        {
            issues.push(WorkflowIssue::new(
                ignore.range,
                format!(
                    "Both `{include_key}` and `{ignore_key}` cannot be used on the same `{event_name}` event."
                ),
                format!("Use only `{include_key}` with `!` negation patterns instead."),
            ));
        }
    }
}

fn validate_image_version(config: &SpannedNode, issues: &mut Vec<WorkflowIssue>) {
    let Some(entries) = config.as_map() else {
        return;
    };
    for field in ["names", "versions"] {
        if let Some((key, value)) = get_entry(entries, field)
            && value.as_seq().is_some_and(<[SpannedNode]>::is_empty)
        {
            issues.push(WorkflowIssue::new(
                key.range,
                format!("`image_version.{field}` must not be empty."),
                format!("Add at least one pattern to `{field}` or remove the key."),
            ));
        }
    }
}

fn validate_workflow_dispatch(
    config: &SpannedNode,
    workflow_inputs: &mut FxHashMap<String, ExprType>,
    issues: &mut Vec<WorkflowIssue>,
) {
    let Some(inputs_node) = config.as_map().and_then(|c| get(c, "inputs")) else {
        return;
    };
    let Some(inputs) = inputs_node.as_map() else {
        return;
    };
    if inputs.len() > MAX_WORKFLOW_DISPATCH_INPUTS {
        issues.push(WorkflowIssue::new(
            inputs_node.range,
            format!(
                "`workflow_dispatch` declares {} inputs, exceeding GitHub's limit of {MAX_WORKFLOW_DISPATCH_INPUTS}.",
                inputs.len()
            ),
            "Reduce the number of `workflow_dispatch` inputs to 25 or fewer.",
        ));
    }
    for (name_key, input_cfg) in inputs {
        let lower = name_key.text.text().to_ascii_lowercase_cow().into_owned();
        let mut input_type = ExprType::String;
        if let Some(entries) = input_cfg.as_map() {
            let declared_type = get(entries, "type").and_then(SpannedNode::as_str);
            input_type = match declared_type {
                Some("boolean") => ExprType::Bool,
                Some("number") => ExprType::Number,
                _ => ExprType::String,
            };

            let options_entry = get_entry(entries, "options");
            if declared_type == Some("choice") {
                match options_entry.and_then(|(_, v)| v.as_seq()) {
                    Some(opts) if !opts.is_empty() => {
                        let mut seen = FxHashSet::default();
                        for opt in opts {
                            if let Some(s) = opt.as_str()
                                && !seen.insert(s)
                            {
                                issues.push(WorkflowIssue::new(
                                    opt.range,
                                    format!(
                                        "Duplicate option `{s}` in `workflow_dispatch` input `{}`.",
                                        name_key.text.text()
                                    ),
                                    "Remove the duplicate option.",
                                ));
                            }
                        }
                        if let Some(default_node) = get(entries, "default")
                            && let Some(default_str) = default_node.as_str()
                            && !default_str.contains("${{")
                            && !opts.iter().any(|o| o.as_str() == Some(default_str))
                        {
                            issues.push(WorkflowIssue::new(
                                default_node.range,
                                format!(
                                    "Default value `{default_str}` for choice input `{}` is not listed in `options`.",
                                    name_key.text.text()
                                ),
                                "Set `default` to one of the values in `options`.",
                            ));
                        }
                    }
                    _ => {
                        issues.push(WorkflowIssue::new(
                            name_key.range,
                            format!(
                                "Input `{}` has `type: choice` but does not define any `options`.",
                                name_key.text.text()
                            ),
                            "Add a non-empty `options` list for this choice input.",
                        ));
                    }
                }
            } else if let Some((opt_key, _)) = options_entry {
                issues.push(WorkflowIssue::new(
                    opt_key.range,
                    format!(
                        "`options` is only valid when `type` is `choice` on input `{}`.",
                        name_key.text.text()
                    ),
                    "Set `type: choice` or remove `options`.",
                ));
            }

            if let Some(default_node) = get(entries, "default") {
                validate_input_default_literal(
                    name_key.text.text(),
                    declared_type,
                    default_node,
                    issues,
                );
            }
        }
        workflow_inputs
            .entry(lower)
            .and_modify(|existing| *existing = existing.clone().merge(input_type.clone()))
            .or_insert(input_type);
    }
}

fn validate_workflow_call(
    config: &SpannedNode,
    only_workflow_call: bool,
    info: &mut TriggerInfo,
    issues: &mut Vec<WorkflowIssue>,
) {
    let Some(entries) = config.as_map() else {
        return;
    };

    if let Some(inputs) = get(entries, "inputs").and_then(SpannedNode::as_map) {
        let mut prior = FxHashMap::default();
        for (name_key, input_cfg) in inputs {
            let lower = name_key.text.text().to_ascii_lowercase_cow().into_owned();
            info.workflow_call_prior_inputs
                .insert(lower.clone(), prior.clone());

            let mut input_type = ExprType::String;
            if let Some(cfg_entries) = input_cfg.as_map() {
                let declared_type = get(cfg_entries, "type").and_then(SpannedNode::as_str);
                let expected = match declared_type {
                    Some("boolean") => {
                        input_type = ExprType::Bool;
                        Some(ExpectedFieldType::Bool)
                    }
                    Some("number") => {
                        input_type = ExprType::Number;
                        Some(ExpectedFieldType::Number)
                    }
                    _ => None,
                };
                info.workflow_call_input_expected_types
                    .insert(lower.clone(), expected);

                let is_required = get(cfg_entries, "required")
                    .and_then(SpannedNode::as_bool)
                    .unwrap_or(false);
                if let Some(default_node) = get(cfg_entries, "default") {
                    if is_required {
                        issues.push(WorkflowIssue::new(
                            default_node.range,
                            format!(
                                "Required `workflow_call` input `{}` also sets a `default` value, which will never be used.",
                                name_key.text.text()
                            ),
                            "Remove `default` or set `required: false`.",
                        ));
                    }
                    validate_input_default_literal(
                        name_key.text.text(),
                        declared_type,
                        default_node,
                        issues,
                    );
                }
            }
            prior.insert(lower.clone(), input_type.clone());
            info.workflow_inputs
                .entry(lower)
                .and_modify(|existing| *existing = existing.clone().merge(input_type.clone()))
                .or_insert(input_type);
        }
    }

    // Only close `secrets.*` when `workflow_call` explicitly declares a `secrets:` mapping.
    // Omitting `secrets:` allows callers to forward arbitrary secrets via `secrets: inherit`.
    if only_workflow_call && let Some(secrets_node) = get(entries, "secrets") {
        let mut secrets = FxHashSet::default();
        if let Some(declared) = secrets_node.as_map() {
            for (secret_key, _) in declared {
                secrets.insert(secret_key.text.text().to_ascii_lowercase_cow().into_owned());
            }
            info.workflow_call_only_secrets = Some(secrets);
        }
    }
}

fn validate_input_default_literal(
    input_name: &str,
    declared_type: Option<&str>,
    default_node: &SpannedNode,
    issues: &mut Vec<WorkflowIssue>,
) {
    if default_node.as_str().is_some_and(|s| s.contains("${{")) {
        return;
    }
    match declared_type {
        Some("boolean") => {
            let valid = matches!(default_node.kind, NodeKind::Bool(_))
                || default_node.as_str().is_some_and(|s| {
                    s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("false")
                });
            if !valid {
                issues.push(WorkflowIssue::new(
                    default_node.range,
                    format!(
                        "Input `{input_name}` has `type: boolean`, so its `default` must be `true` or `false`."
                    ),
                    "Set `default` to a boolean value.",
                ));
            }
        }
        Some("number") => {
            let valid = matches!(default_node.kind, NodeKind::Number(_))
                || default_node
                    .as_str()
                    .is_some_and(|s| s.parse::<f64>().is_ok());
            if !valid {
                issues.push(WorkflowIssue::new(
                    default_node.range,
                    format!(
                        "Input `{input_name}` has `type: number`, so its `default` must be a number."
                    ),
                    "Set `default` to a numeric value.",
                ));
            }
        }
        _ => {}
    }
}

fn static_concurrency_group(concurrency: &SpannedNode) -> Option<(&str, TextRange)> {
    match &concurrency.kind {
        NodeKind::Str(text) if !text.text().contains("${{") => {
            Some((text.text(), concurrency.range))
        }
        NodeKind::Map(entries) => {
            let group = get(entries, "group")?;
            let text = group.as_str().filter(|s| !s.contains("${{"))?;
            Some((text, concurrency.range))
        }
        _ => None,
    }
}

fn validate_concurrency_options(concurrency: &SpannedNode, issues: &mut Vec<WorkflowIssue>) {
    let Some(entries) = concurrency.as_map() else {
        return;
    };
    let queue_max = get_entry(entries, "queue").filter(|(_, v)| v.as_str() == Some("max"));
    let cancel_true = get(entries, "cancel-in-progress")
        .and_then(SpannedNode::as_bool)
        .unwrap_or(false);
    if let Some((queue_key, _)) = queue_max
        && cancel_true
    {
        issues.push(WorkflowIssue::new(
            queue_key.range,
            "`queue: max` cannot be combined with `cancel-in-progress: true`.",
            "Remove `queue: max` or set `cancel-in-progress: false`.",
        ));
    }
}

fn check_untrusted_cache_mode(cache_mode: &SpannedNode, issues: &mut Vec<WorkflowIssue>) {
    if matches!(cache_mode.as_str(), Some("write" | "write-only")) {
        issues.push(WorkflowIssue::new(
            cache_mode.range,
            format!(
                "Setting `cache-mode: {}` on an untrusted trigger (`pull_request_target`, `workflow_run`, or `issue_comment`) enables cache poisoning.",
                cache_mode.as_str().unwrap_or("")
            ),
            "Use `cache-mode: read` or `cache-mode: none` on workflows triggered by untrusted events.",
        ));
    }
}

/// Collects the declared output names of a regular job, or `None` when outputs are dynamic or the
/// job calls a reusable workflow (whose outputs live in another file).
fn collect_job_outputs(entries: &[(SpannedKey, SpannedNode)]) -> Option<FxHashSet<String>> {
    if get(entries, "uses").is_some() {
        return None;
    }
    let Some(outputs) = get(entries, "outputs") else {
        return Some(FxHashSet::default());
    };
    let entries = outputs.as_map()?;
    let mut names = FxHashSet::default();
    for (key, _) in entries {
        if key.text.text().contains("${{") {
            return None;
        }
        names.insert(key.text.text().to_ascii_lowercase_cow().into_owned());
    }
    Some(names)
}

/// Reports invalid job IDs, `needs` entries naming unknown jobs, and dependency cycles using a
/// dense integer-indexed adjacency list (no string hashing or cloning during DFS).
fn validate_job_graph(
    jobs: &[(SpannedKey, SpannedNode)],
    jobs_range: TextRange,
    issues: &mut Vec<WorkflowIssue>,
) {
    if jobs.is_empty() {
        issues.push(WorkflowIssue::new(
            jobs_range,
            "The workflow has no jobs.",
            "Add at least one job under `jobs`.",
        ));
        return;
    }

    let mut id_to_idx: FxHashMap<String, usize> =
        FxHashMap::with_capacity_and_hasher(jobs.len(), Default::default());
    for (idx, (key, _)) in jobs.iter().enumerate() {
        let id = key.text.text();
        check_identifier(id, key.range, issues);
        id_to_idx.insert(id.to_ascii_lowercase_cow().into_owned(), idx);
    }

    let mut adjacency: Vec<Vec<(usize, &str, TextRange)>> = Vec::with_capacity(jobs.len());
    let mut all_have_needs = true;
    for (idx, (key, job)) in jobs.iter().enumerate() {
        let needs = job
            .as_map()
            .and_then(|entries| get(entries, "needs"))
            .map_or_else(Vec::new, needs_entries);
        if needs.is_empty() {
            all_have_needs = false;
        }
        let mut edges = Vec::with_capacity(needs.len());
        for (need, range) in needs {
            let need_lower = need.to_ascii_lowercase_cow();
            match id_to_idx.get(need_lower.as_ref()).copied() {
                Some(target) if target == idx => {
                    issues.push(WorkflowIssue::new(
                        range,
                        format!("Job `{need}` cannot depend on itself."),
                        "Remove the job's own ID from `needs`.",
                    ));
                }
                Some(target) => edges.push((target, need, range)),
                None => {
                    issues.push(WorkflowIssue::new(
                        range,
                        format!("Job `{}` depends on unknown job `{need}`.", key.text.text()),
                        "Use the ID of a job defined under `jobs`.",
                    ));
                }
            }
        }
        adjacency.push(edges);
    }

    if all_have_needs {
        issues.push(WorkflowIssue::new(
            jobs[0].0.range,
            "Every job depends on another job, so no job can start.",
            "Remove `needs` from at least one job.",
        ));
    }

    // Three-colour DFS: 0 = unvisited, 1 = on current path, 2 = finished.
    let mut colours = vec![0u8; jobs.len()];
    for idx in 0..jobs.len() {
        if colours[idx] == 0 {
            visit_job(idx, &adjacency, &mut colours, issues);
        }
    }
}

fn visit_job(
    job: usize,
    adjacency: &[Vec<(usize, &str, TextRange)>],
    colours: &mut [u8],
    issues: &mut Vec<WorkflowIssue>,
) {
    colours[job] = 1;
    for &(target, need_name, range) in &adjacency[job] {
        match colours[target] {
            0 => visit_job(target, adjacency, colours, issues),
            1 => issues.push(WorkflowIssue::new(
                range,
                format!("Depending on `{need_name}` creates a cycle in the job dependency graph."),
                "Remove one of the `needs` entries that form the cycle.",
            )),
            _ => {}
        }
    }
    colours[job] = 2;
}

fn needs_entries(needs: &SpannedNode) -> Vec<(&str, TextRange)> {
    match &needs.kind {
        NodeKind::Str(id) if !id.text().contains("${{") => vec![(id.text(), needs.range)],
        NodeKind::Seq(items) => items
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .filter(|id| !id.contains("${{"))
                    .map(|id| (id, item.range))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn check_identifier(id: &str, range: TextRange, issues: &mut Vec<WorkflowIssue>) -> bool {
    if id.starts_with("__") {
        issues.push(WorkflowIssue::new(
            range,
            format!("The ID `{id}` is reserved."),
            "IDs starting with `__` are reserved for GitHub. Rename it.",
        ));
        return false;
    }
    let mut chars = id.chars();
    let valid = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && id.len() < MAX_ID_LENGTH;
    if !valid {
        issues.push(WorkflowIssue::new(
            range,
            format!("Invalid ID `{id}`."),
            format!(
                "IDs start with a letter or `_`, contain only letters, digits, `_` and `-`, and are shorter than {MAX_ID_LENGTH} characters."
            ),
        ));
    }
    valid
}

/// What expressions in one job can refer to.
struct JobScope {
    needs: FxHashSet<String>,
    matrix_types: Option<FxHashMap<String, ExprType>>,
    matrix_is_dynamic: bool,
    /// Shared step-ID sets visible at each step position, in lowercase.
    available_steps: FxHashMap<StepPos, Rc<FxHashSet<String>>>,
    /// Code-execution `with:` input names for steps whose `uses:` is a known code sink.
    step_code_sinks: FxHashMap<StepPos, &'static [&'static str]>,
}

impl JobScope {
    fn new(
        job_id: &str,
        entries: &[(SpannedKey, SpannedNode)],
        workflow_conc_group: Option<(&str, TextRange)>,
        has_untrusted_trigger: bool,
        issues: &mut Vec<WorkflowIssue>,
    ) -> Self {
        let needs = get(entries, "needs")
            .map_or_else(Vec::new, needs_entries)
            .into_iter()
            .map(|(need, _)| need.to_ascii_lowercase_cow().into_owned())
            .collect();

        if let Some(shell) = get(entries, "defaults")
            .and_then(SpannedNode::as_map)
            .and_then(|d| get(d, "run"))
            .and_then(SpannedNode::as_map)
            .and_then(|r| get(r, "shell"))
        {
            validate_shell(shell, issues);
        }

        if let Some(conc) = get(entries, "concurrency") {
            validate_concurrency_options(conc, issues);
            if let (Some((wf_group, _)), Some((job_group, job_range))) =
                (workflow_conc_group, static_concurrency_group(conc))
                && wf_group == job_group
            {
                issues.push(WorkflowIssue::new(
                    job_range,
                    format!(
                        "Job `{job_id}` uses the same concurrency group `{job_group}` as the workflow, which causes a deadlock."
                    ),
                    "Use a distinct concurrency group for the job or remove one of the `concurrency` blocks.",
                ));
            }
        }

        if has_untrusted_trigger && let Some(cache_mode) = get(entries, "cache-mode") {
            check_untrusted_cache_mode(cache_mode, issues);
        }

        let matrix = get(entries, "strategy")
            .and_then(SpannedNode::as_map)
            .and_then(|strategy| get(strategy, "matrix"));
        let (matrix_types, matrix_is_dynamic) = match matrix {
            Some(matrix) => analyze_matrix(matrix, issues),
            None => (Some(FxHashMap::default()), false),
        };

        let runs_on_node = get(entries, "runs-on");
        if let Some(group) = runs_on_node
            .and_then(SpannedNode::as_map)
            .and_then(|runs_on| get(runs_on, "group"))
        {
            validate_runner_group(group, issues);
        }

        let matrix_runner_labels = runs_on_node
            .zip(matrix)
            .map_or_else(Vec::new, |(runs_on, matrix)| {
                extract_matrix_runner_labels(runs_on, matrix)
            });
        let inferred_os = runs_on_node
            .and_then(|runs_on| validate_runs_on(runs_on, &matrix_runner_labels, issues));

        if let Some(container) = get(entries, "container") {
            validate_container(container, "job container", inferred_os, issues);
        }
        let services = get(entries, "services").and_then(SpannedNode::as_map);
        for (svc_key, service) in services.into_iter().flatten() {
            validate_container(
                service,
                &format!("service `{}`", svc_key.text.text()),
                inferred_os,
                issues,
            );
        }

        let mut steps = StepWalker {
            inferred_os,
            ..StepWalker::default()
        };
        if let Some(items) = get(entries, "steps").and_then(SpannedNode::as_seq) {
            steps.walk(items, issues);
        }
        if let Some(uses) = get(entries, "uses") {
            validate_reusable_workflow_uses(uses, issues);
        }

        Self {
            needs,
            matrix_types,
            matrix_is_dynamic,
            available_steps: steps.available,
            step_code_sinks: steps.code_sinks,
        }
    }
}

/// Extracts string runner labels from a matrix axis referenced directly by `runs-on: ${{ matrix.<key> }}`
/// or inside a `runs-on: [..., ${{ matrix.<key> }}]` list.
fn extract_matrix_runner_labels<'a>(
    runs_on: &SpannedNode,
    matrix: &'a SpannedNode,
) -> Vec<(&'a str, TextRange)> {
    let Some(matrix_entries) = matrix.as_map() else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    let collect_key = |s: &str, out: &mut Vec<String>| {
        if let Some(inner) = s
            .trim()
            .strip_prefix("${{")
            .and_then(|r| r.strip_suffix("}}"))
            && let Some(prop) = inner.trim().strip_prefix("matrix.")
            && !prop.contains(['.', '[', ' ', '(', ')'])
        {
            out.push(prop.to_ascii_lowercase_cow().into_owned());
        }
    };
    match &runs_on.kind {
        NodeKind::Str(s) => collect_key(s.text(), &mut keys),
        NodeKind::Seq(items) => {
            for item in items {
                if let Some(s) = item.as_str() {
                    collect_key(s, &mut keys);
                }
            }
        }
        _ => {}
    }
    let mut labels = Vec::new();
    for axis in keys {
        for (k, v) in matrix_entries {
            if k.text.text().eq_ignore_ascii_case(&axis)
                && let Some(items) = v.as_seq()
            {
                for item in items {
                    if let Some(s) = item.as_str()
                        && !s.contains("${{")
                    {
                        labels.push((s, item.range));
                    }
                }
            }
        }
    }
    labels
}

fn validate_runner_group(group: &SpannedNode, issues: &mut Vec<WorkflowIssue>) {
    let Some(name) = group.as_str().filter(|name| !name.contains("${{")) else {
        return;
    };
    let Some((prefix, rest)) = name.split_once('/') else {
        return;
    };
    if !matches!(prefix, "organization" | "org" | "enterprise" | "ent")
        || rest.is_empty()
        || rest.contains('/')
    {
        issues.push(WorkflowIssue::new(
            group.range,
            format!("Invalid runner group name `{name}`."),
            "Name the group alone, or prefix it with `organization/` (`org/`) or `enterprise/` (`ent/`) to target a single runner group.",
        ));
    }
}

/// Validates a job or service container: requires `image`, rejects hardcoded plaintext passwords,
/// and reports non-Linux runners that cannot run Docker containers.
fn validate_container(
    container: &SpannedNode,
    label: &str,
    inferred_os: Option<RunnerOs>,
    issues: &mut Vec<WorkflowIssue>,
) {
    if matches!(inferred_os, Some(RunnerOs::MacOs | RunnerOs::Windows)) {
        issues.push(WorkflowIssue::new(
            container.range,
            format!(
                "The {label} requires a Linux runner, but this job runs on a non-Linux runner."
            ),
            "Use a Linux runner such as `ubuntu-latest` for jobs with containers or services.",
        ));
    }
    let Some(entries) = container.as_map() else {
        return;
    };
    if get(entries, "image").is_none() {
        issues.push(WorkflowIssue::new(
            container.range,
            "The container has no image.",
            "Set `image` to a Docker image such as `node:22`.",
        ));
    }
    if let Some(password) = get(entries, "credentials")
        .and_then(SpannedNode::as_map)
        .and_then(|creds| get(creds, "password"))
    {
        let is_hardcoded = match &password.kind {
            NodeKind::Str(s) => !s.text().is_empty() && !s.text().contains("${{"),
            NodeKind::Number(_) | NodeKind::Bool(_) => true,
            _ => false,
        };
        if is_hardcoded {
            issues.push(WorkflowIssue::new(
                password.range,
                format!("Hardcoded container registry password in {label}."),
                "Store the password as a secret and reference `${{ secrets.<NAME> }}`.",
            ));
        }
    }
}

/// Validates matrix axes, infers static `ExprType` for every matrix property, and checks
/// `matrix.exclude` filters against declared axes.
fn analyze_matrix(
    matrix: &SpannedNode,
    issues: &mut Vec<WorkflowIssue>,
) -> (Option<FxHashMap<String, ExprType>>, bool) {
    let Some(entries) = matrix.as_map() else {
        return (None, true);
    };

    let mut types: FxHashMap<String, ExprType> = FxHashMap::default();
    let mut axes: FxHashMap<String, &[SpannedNode]> = FxHashMap::default();
    let mut include_items: Option<&[SpannedNode]> = None;
    let mut exclude_items: Option<&[SpannedNode]> = None;
    let mut is_dynamic = false;

    for (key, value) in entries {
        let name = key.text.text();
        if name.contains("${{") {
            is_dynamic = true;
            continue;
        }
        match name {
            "include" => match value.as_seq() {
                Some(items) => {
                    include_items = Some(items);
                    for item in items {
                        if let Some(map) = item.as_map() {
                            for (k, v) in map {
                                if k.text.text().contains("${{") {
                                    is_dynamic = true;
                                    continue;
                                }
                                let lower = k.text.text().to_ascii_lowercase_cow().into_owned();
                                let ty = node_to_expr_type(v);
                                types
                                    .entry(lower)
                                    .and_modify(|existing| {
                                        *existing = existing.clone().merge(ty.clone());
                                    })
                                    .or_insert(ty);
                            }
                        } else {
                            is_dynamic = true;
                        }
                    }
                }
                None => is_dynamic = true,
            },
            "exclude" => {
                exclude_items = value.as_seq();
            }
            _ => {
                let lower = name.to_ascii_lowercase_cow().into_owned();
                if let Some(items) = value.as_seq() {
                    if items.is_empty() {
                        issues.push(WorkflowIssue::new(
                            key.range,
                            format!("Matrix vector `{name}` has no values."),
                            "Add at least one value, or remove the vector.",
                        ));
                    }
                    axes.insert(lower.clone(), items);
                    let inferred = items
                        .iter()
                        .map(node_to_expr_type)
                        .reduce(ExprType::merge)
                        .unwrap_or(ExprType::Any);
                    types
                        .entry(lower)
                        .and_modify(|existing| {
                            *existing = existing.clone().merge(inferred.clone());
                        })
                        .or_insert(inferred);
                } else {
                    types.entry(lower).or_insert(ExprType::Any);
                }
            }
        }
    }

    if !is_dynamic && let Some(excludes) = exclude_items {
        let all_known_keys: FxHashSet<String> = types.keys().cloned().collect();

        for exclude in excludes {
            let Some(filter_entries) = exclude.as_map() else {
                continue;
            };
            for (filter_key, filter_val) in filter_entries {
                let name = filter_key.text.text();
                if name.contains("${{") || node_contains_expression(filter_val) {
                    continue;
                }
                let lower = name.to_ascii_lowercase_cow();
                if !all_known_keys.contains(lower.as_ref()) {
                    issues.push(WorkflowIssue::new(
                        filter_key.range,
                        format!(
                            "`{name}` in `matrix.exclude` does not exist in `strategy.matrix`."
                        ),
                        "Match a key defined in `strategy.matrix`, or remove this entry from `exclude`.",
                    ));
                    continue;
                }
                if let Some(axis_values) = axes.get(lower.as_ref())
                    && !axis_values.is_empty()
                    && !axis_values.iter().any(node_contains_expression)
                {
                    let matched_in_axis = axis_values
                        .iter()
                        .any(|candidate| matrix_value_matches(candidate, filter_val));
                    let matched_in_include = include_items.into_iter().flatten().any(|inc| {
                        inc.as_map().is_some_and(|map| {
                            map.iter().any(|(k, v)| {
                                k.text.text().eq_ignore_ascii_case(name)
                                    && (node_contains_expression(v)
                                        || matrix_value_matches(v, filter_val))
                            })
                        })
                    });
                    if !matched_in_axis && !matched_in_include {
                        issues.push(WorkflowIssue::new(
                            filter_val.range,
                            format!(
                                "Value in `matrix.exclude` does not match any value in matrix axis `{name}`."
                            ),
                            "Match an existing value in the matrix axis or remove the ineffective exclude rule.",
                        ));
                    }
                }
            }
        }
    }

    if is_dynamic {
        (None, true)
    } else {
        (Some(types), false)
    }
}

fn node_to_expr_type(node: &SpannedNode) -> ExprType {
    match &node.kind {
        NodeKind::Null => ExprType::Null,
        NodeKind::Bool(_) => ExprType::Bool,
        NodeKind::Number(_) => ExprType::Number,
        NodeKind::Str(s) if s.text().contains("${{") => infer_standalone_expression_type(s.text()),
        NodeKind::Str(_) => ExprType::String,
        NodeKind::Seq(items) => {
            let elem = items
                .iter()
                .map(node_to_expr_type)
                .reduce(ExprType::merge)
                .unwrap_or(ExprType::Any);
            ExprType::Array(Box::new(elem))
        }
        NodeKind::Map(entries) => {
            let mut fields = FxHashMap::default();
            for (k, v) in entries {
                if k.text.text().contains("${{") {
                    return ExprType::AnyObject;
                }
                fields.insert(
                    k.text.text().to_ascii_lowercase_cow().into_owned(),
                    node_to_expr_type(v),
                );
            }
            ExprType::Object(ObjectShape::closed(fields))
        }
        NodeKind::Invalid => ExprType::Any,
    }
}

fn node_contains_expression(node: &SpannedNode) -> bool {
    match &node.kind {
        NodeKind::Str(s) => s.text().contains("${{"),
        NodeKind::Seq(items) => items.iter().any(node_contains_expression),
        NodeKind::Map(entries) => entries
            .iter()
            .any(|(k, v)| k.text.text().contains("${{") || node_contains_expression(v)),
        _ => false,
    }
}

/// Checks whether a `matrix.exclude` filter value matches a candidate matrix value.
/// Strings compare case-insensitively and mapping filters match subsets of candidate mappings.
fn matrix_value_matches(candidate: &SpannedNode, filter: &SpannedNode) -> bool {
    match (&candidate.kind, &filter.kind) {
        (NodeKind::Null, NodeKind::Null) => true,
        (NodeKind::Bool(a), NodeKind::Bool(b)) => a == b,
        (NodeKind::Number(a), NodeKind::Number(b)) => {
            a.text() == b.text()
                || a.text()
                    .parse::<f64>()
                    .ok()
                    .zip(b.text().parse::<f64>().ok())
                    .is_some_and(|(x, y)| x == y)
        }
        (NodeKind::Str(a), NodeKind::Str(b)) => a.text().eq_ignore_ascii_case(b.text()),
        (NodeKind::Number(a), NodeKind::Str(b)) | (NodeKind::Str(b), NodeKind::Number(a)) => {
            a.text() == b.text()
        }
        (NodeKind::Seq(a), NodeKind::Seq(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(x, y)| matrix_value_matches(x, y))
        }
        (NodeKind::Map(cand_map), NodeKind::Map(filter_map)) => {
            filter_map.iter().all(|(fk, fv)| {
                cand_map.iter().any(|(ck, cv)| {
                    ck.text.text().eq_ignore_ascii_case(fk.text.text())
                        && matrix_value_matches(cv, fv)
                })
            })
        }
        _ => false,
    }
}

#[derive(Default)]
struct StepWalker {
    inferred_os: Option<RunnerOs>,
    /// Lowercase IDs of all steps seen so far in the job, for duplicate detection.
    all_ids: FxHashSet<String>,
    available: FxHashMap<StepPos, Rc<FxHashSet<String>>>,
    code_sinks: FxHashMap<StepPos, &'static [&'static str]>,
}

impl StepWalker {
    fn walk(&mut self, steps: &[SpannedNode], issues: &mut Vec<WorkflowIssue>) {
        // Share the visible set across steps via `Rc`, cloning only when a step introduces an ID.
        let mut visible = Rc::new(FxHashSet::default());
        for (index, step) in steps.iter().enumerate() {
            let Some(entries) = step.as_map() else {
                continue;
            };
            self.available.insert((index, None), Rc::clone(&visible));
            if let Some(parallel) = get(entries, "parallel").and_then(SpannedNode::as_seq) {
                let mut group_ids = Vec::new();
                for (inner_index, inner) in parallel.iter().enumerate() {
                    let Some(inner_entries) = inner.as_map() else {
                        continue;
                    };
                    let pos = (index, Some(inner_index));
                    self.available.insert(pos, Rc::clone(&visible));
                    self.check_parallel_restrictions(inner_entries, issues);
                    self.check_step(inner_entries, pos, &visible, issues);
                    if let Some(id) = self.register_id(inner_entries, issues) {
                        group_ids.push(id);
                    }
                }
                self.register_id(entries, issues);
                if !group_ids.is_empty() {
                    let mut next = (*visible).clone();
                    next.extend(group_ids);
                    visible = Rc::new(next);
                }
                continue;
            }
            let pos = (index, None);
            self.check_step(entries, pos, &visible, issues);
            if let Some(id) = self.register_id(entries, issues) {
                let mut next = (*visible).clone();
                next.insert(id);
                visible = Rc::new(next);
            }
        }
    }

    fn check_parallel_restrictions(
        &self,
        entries: &[(SpannedKey, SpannedNode)],
        issues: &mut Vec<WorkflowIssue>,
    ) {
        for forbidden in ["background", "wait", "wait-all", "cancel", "parallel"] {
            if let Some((key, _)) = get_entry(entries, forbidden) {
                issues.push(WorkflowIssue::new(
                    key.range,
                    format!("`{forbidden}` is not allowed inside a `parallel` block."),
                    "Steps inside a `parallel` block already run concurrently and are waited on automatically.",
                ));
            }
        }
    }

    /// Validates a step's ID and records it. Returns the lowercase ID when it is new and valid.
    fn register_id(
        &mut self,
        entries: &[(SpannedKey, SpannedNode)],
        issues: &mut Vec<WorkflowIssue>,
    ) -> Option<String> {
        let id_node = get(entries, "id")?;
        let id = id_node.as_str().filter(|id| !id.contains("${{"))?;
        if !check_identifier(id, id_node.range, issues) {
            return None;
        }
        let lower = id.to_ascii_lowercase_cow().into_owned();
        if !self.all_ids.insert(lower.clone()) {
            issues.push(WorkflowIssue::new(
                id_node.range,
                format!("Duplicate step ID `{id}` in this job."),
                "Step IDs are compared case-insensitively. Give each step a unique ID.",
            ));
            return None;
        }
        Some(lower)
    }

    fn check_step(
        &mut self,
        entries: &[(SpannedKey, SpannedNode)],
        pos: StepPos,
        visible: &FxHashSet<String>,
        issues: &mut Vec<WorkflowIssue>,
    ) {
        let own_id = get(entries, "id").and_then(SpannedNode::as_str);
        if let Some(run_node) = get(entries, "run")
            && let Some(run) = run_node.as_str()
        {
            for (command, advice) in DEPRECATED_COMMANDS {
                if run.contains(command) {
                    issues.push(WorkflowIssue::new(
                        run_node.range,
                        format!("Deprecated workflow command `{command}`."),
                        *advice,
                    ));
                }
            }
        }
        if let Some(shell) = get(entries, "shell") {
            validate_shell(shell, issues);
        }
        if let Some(uses) = get(entries, "uses") {
            validate_step_uses(uses, self.inferred_os, issues);
            if let Some(uses_str) = uses.as_str() {
                if let Some(sinks) = lookup_code_sinks(uses_str) {
                    self.code_sinks.insert(pos, sinks);
                }
                check_dangerous_checkout(uses_str, entries, issues);
            }
        }
        if let Some(wait) = get(entries, "wait") {
            let targets = match &wait.kind {
                NodeKind::Seq(items) => items.as_slice(),
                _ => slice::from_ref(wait),
            };
            for target in targets {
                self.check_target(target, own_id, visible, issues);
            }
        }
        if let Some(wait_all) = get(entries, "wait-all")
            && wait_all.as_bool() == Some(false)
        {
            issues.push(WorkflowIssue::new(
                wait_all.range,
                "The value of `wait-all` must be `true` or omitted.",
                "Write `wait-all:` or `wait-all: true`.",
            ));
        }
        if let Some(cancel) = get(entries, "cancel") {
            self.check_target(cancel, own_id, visible, issues);
        }
    }

    /// Checks a `wait` or `cancel` target against GitHub's converter rules: it cannot be reserved,
    /// cannot reference the step itself, and must name an earlier step ID. GitHub accepts `wait`
    /// on non-background steps at runtime, so `background: true` is not required here.
    fn check_target(
        &self,
        target: &SpannedNode,
        own_id: Option<&str>,
        visible: &FxHashSet<String>,
        issues: &mut Vec<WorkflowIssue>,
    ) {
        let Some(id) = target.as_str().filter(|id| !id.contains("${{")) else {
            return;
        };
        let lower = id.to_ascii_lowercase_cow();
        let (message, advice) = if id.starts_with("__") {
            (
                format!("Step ID `{id}` is reserved."),
                "IDs starting with `__` are reserved for GitHub.",
            )
        } else if own_id.is_some_and(|own| own.eq_ignore_ascii_case(id)) {
            (
                format!("Step `{id}` cannot refer to itself."),
                "Name a different, earlier step.",
            )
        } else if !visible.contains(lower.as_ref()) {
            (
                format!("Unknown step ID `{id}`."),
                "Name the `id` of an earlier step in this job.",
            )
        } else {
            return;
        };
        issues.push(WorkflowIssue::new(target.range, message, advice));
    }
}

fn lookup_code_sinks(uses: &str) -> Option<&'static [&'static str]> {
    let repo = uses.split_once('@').map_or(uses, |(r, _)| r);
    CODE_EXECUTION_ACTION_SINKS
        .iter()
        .find(|(action, _)| repo.eq_ignore_ascii_case(action))
        .map(|(_, sinks)| *sinks)
}

fn check_dangerous_checkout(
    uses: &str,
    entries: &[(SpannedKey, SpannedNode)],
    issues: &mut Vec<WorkflowIssue>,
) {
    let repo = uses.split_once('@').map_or(uses, |(r, _)| r);
    if !repo.eq_ignore_ascii_case("actions/checkout") {
        return;
    }
    if let Some(unsafe_flag) = get(entries, "with")
        .and_then(SpannedNode::as_map)
        .and_then(|with| get(with, "allow-unsafe-pr-checkout"))
        && (unsafe_flag.as_bool() == Some(true)
            || unsafe_flag
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("true")))
    {
        issues.push(WorkflowIssue::new(
            unsafe_flag.range,
            "`allow-unsafe-pr-checkout: true` disables `actions/checkout` protection against checking out untrusted fork code.",
            "Remove `allow-unsafe-pr-checkout: true` and avoid checking out untrusted PR head commits on privileged triggers.",
        ));
    }
}

fn validate_shell(node: &SpannedNode, issues: &mut Vec<WorkflowIssue>) {
    let Some(shell) = node.as_str() else {
        return;
    };
    if shell.contains("${{") || shell.contains("{0}") {
        return;
    }
    let name = shell.rsplit(['/', '\\']).next().unwrap_or(shell);
    let lower = name.trim_end_matches(".exe").to_ascii_lowercase_cow();
    if !BUILTIN_SHELLS.contains(&lower.as_ref()) {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Unknown shell `{shell}`."),
            format!(
                "Use one of {} or a custom command template containing `{{0}}`.",
                BUILTIN_SHELLS
                    .iter()
                    .map(|shell| format!("`{shell}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        ));
    }
}

fn validate_step_uses(
    node: &SpannedNode,
    inferred_os: Option<RunnerOs>,
    issues: &mut Vec<WorkflowIssue>,
) {
    let Some(uses) = node.as_str() else {
        return;
    };
    if uses.contains("${{") {
        return;
    }
    if uses.starts_with("docker://") {
        if matches!(inferred_os, Some(RunnerOs::MacOs | RunnerOs::Windows)) {
            issues.push(WorkflowIssue::new(
                node.range,
                format!("Docker action `{uses}` requires a Linux runner."),
                "Run this job on a Linux runner such as `ubuntu-latest`.",
            ));
        }
        return;
    }
    if uses.starts_with("./") || uses.starts_with(".\\") || uses.starts_with("$/") {
        return;
    }

    let mut at_parts = uses.split('@');
    let (Some(repository), Some(reference), None) =
        (at_parts.next(), at_parts.next(), at_parts.next())
    else {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Invalid action reference `{uses}`."),
            "Use `owner/repo@ref`, `owner/repo/path@ref`, `./local-path`, `$/path`, or `docker://image`.",
        ));
        return;
    };

    let segments: Vec<&str> = repository.split(['/', '\\']).collect();
    if segments.len() < 2 || segments[0].is_empty() || segments[1].is_empty() {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Invalid action reference `{uses}`."),
            "Use `owner/repo@ref` or `owner/repo/path@ref`.",
        ));
        return;
    }

    if segments.len() >= 4 && segments[2] == ".github" && segments[3] == "workflows" {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Reusable workflow `{uses}` cannot be called from a step."),
            "Reference reusable workflows at `jobs.<job_id>.uses` instead of inside `steps`.",
        ));
        return;
    }

    if let Some(ref_err) = validate_git_ref(reference) {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Invalid action reference `{uses}`: {ref_err}."),
            "Specify a valid Git tag, branch name, or full 40-character commit SHA after `@`.",
        ));
        return;
    }

    check_short_sha(reference, node.range, issues);
}

fn validate_reusable_workflow_uses(node: &SpannedNode, issues: &mut Vec<WorkflowIssue>) {
    let Some(uses) = node.as_str() else {
        return;
    };
    if uses.contains("${{") {
        return;
    }
    let is_workflow_file = |name: &str| {
        (name.ends_with(".yml") && name != ".yml") || (name.ends_with(".yaml") && name != ".yaml")
    };

    if let Some(rest) = uses
        .strip_prefix("./")
        .or_else(|| uses.strip_prefix("$/").map(|s| s.trim_start_matches('/')))
    {
        if rest.contains('@') && !uses.starts_with("$/") {
            issues.push(WorkflowIssue::new(
                node.range,
                format!("Local reusable workflow reference `{uses}` cannot include `@ref`."),
                "Remove `@ref` from local reusable workflow paths.",
            ));
            return;
        }
        let path_part = rest.split_once('@').map_or(rest, |(p, _)| p);
        let parts: Vec<&str> = path_part.split('/').collect();
        let valid = parts.len() == 3
            && parts[0] == ".github"
            && matches!(parts[1], "workflows" | "workflows-lab")
            && is_workflow_file(parts[2]);
        if !valid {
            issues.push(WorkflowIssue::new(
                node.range,
                format!("Invalid reusable workflow reference `{uses}`."),
                "Use `./.github/workflows/<file>.yml` or `$/.github/workflows/<file>.yml`.",
            ));
        }
        return;
    }

    let mut at_parts = uses.split('@');
    let (Some(path_part), Some(reference), None) =
        (at_parts.next(), at_parts.next(), at_parts.next())
    else {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Invalid reusable workflow reference `{uses}`."),
            "Use `owner/repo/.github/workflows/<file>.yml@ref`, `./.github/workflows/<file>.yml`, or `$/.github/workflows/<file>.yml`.",
        ));
        return;
    };

    let parts: Vec<&str> = path_part.split('/').collect();
    let valid_path = parts.len() == 5
        && is_valid_nwo_segment(parts[0])
        && is_valid_nwo_segment(parts[1])
        && parts[2] == ".github"
        && matches!(parts[3], "workflows" | "workflows-lab")
        && is_workflow_file(parts[4]);
    if !valid_path {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Invalid reusable workflow reference `{uses}`."),
            "Use `owner/repo/.github/workflows/<file>.yml@ref` at the top level of `.github/workflows/`.",
        ));
        return;
    }

    if let Some(ref_err) = validate_git_ref(reference) {
        issues.push(WorkflowIssue::new(
            node.range,
            format!("Invalid reusable workflow reference `{uses}`: {ref_err}."),
            "Specify a valid Git tag, branch name, or full 40-character commit SHA after `@`.",
        ));
        return;
    }

    check_short_sha(reference, node.range, issues);
}

fn is_valid_nwo_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// Validates Git ref names following GitHub Launch's `ValidateRefName` rules.
fn validate_git_ref(reference: &str) -> Option<&'static str> {
    if reference.is_empty() {
        return Some("no version specified");
    }
    if reference == "@" {
        return Some("version cannot be `@`");
    }
    for forbidden in ["?", "*", "[", "]", "\\", "~", "^", ":", "@{", "..", "//"] {
        if reference.contains(forbidden) {
            return Some("version contains an invalid Git ref sequence");
        }
    }
    if reference.starts_with(['/', '.']) || reference.ends_with(['/', '.']) {
        return Some("version cannot start or end with `/` or `.`");
    }
    for component in reference.split('/') {
        if component.starts_with('.') || component.ends_with(".lock") {
            return Some("version contains an invalid Git ref path component");
        }
    }
    if reference
        .bytes()
        .any(|b| b < 0x20 || b == 0x7f || b.is_ascii_whitespace())
    {
        return Some("version cannot contain whitespace or control characters");
    }
    None
}

fn check_short_sha(reference: &str, range: TextRange, issues: &mut Vec<WorkflowIssue>) {
    if (7..=8).contains(&reference.len()) && reference.bytes().all(|b| b.is_ascii_hexdigit()) {
        issues.push(WorkflowIssue::new(
            range,
            format!(
                "Ref `{reference}` looks like a shortened commit SHA, which GitHub Actions does not support."
            ),
            "Pin to the full 40-character commit SHA or a tag/branch name.",
        ));
    }
}
