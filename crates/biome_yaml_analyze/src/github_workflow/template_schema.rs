//! Structural validation against GitHub's workflow template schema.
//!
//! `schemas/workflow-v1.0.json` is vendored unchanged from `actions/languageservices`
//! (`workflow-parser/src/workflow-v1.0.json`, MIT, see `schemas/LICENSE-actions-languageservices`).
//! The schema is compiled once into a dense arena indexed by [`DefinitionId`], with per-field
//! expression contexts packed into a `Copy` [`AllowedMask`] bitset so validation walks the YAML
//! tree without heap-allocating schema lookups, candidate lists, or context vectors.
//!
//! The reading rules match GitHub's template reader:
//!
//! - A one-of definition matches a node through its direct members of the node's kind.
//! - Mapping keys narrow the candidate mapping definitions; a mapping left with several
//!   candidates is ambiguous, and required properties are checked once one candidate remains.
//! - A non-string scalar that matches no definition is retried as a string.
//! - A standalone single-quoted string expression such as `${{ 'sh {0}' }}` is unescaped to a
//!   literal string before checking whether expressions are allowed in that field.
//! - Allowed contexts accumulate from the root down to the current value.

use std::sync::LazyLock;

use biome_rowan::TextRange;
use biome_string_case::StrLikeExtension;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;

use super::WorkflowIssue;
use super::spanned::{NodeKind, SpannedKey, SpannedNode};

const ROOT_DEFINITION: &str = "workflow-root-strict";
const ANY: &str = "any";
/// GitHub rejects strings with expressions longer than this.
pub const MAX_EXPRESSION_LENGTH: usize = 21_000;

static WORKFLOW_SCHEMA: LazyLock<CompiledSchema> = LazyLock::new(|| {
    CompiledSchema::from_json(include_str!("schemas/workflow-v1.0.json"))
        .expect("the vendored workflow schema is valid")
});

/// Bitset of allowed named contexts and extension functions for a schema location.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AllowedMask(u32);

impl AllowedMask {
    pub const ENV: Self = Self(1 << 0);
    pub const GITHUB: Self = Self(1 << 1);
    pub const INPUTS: Self = Self(1 << 2);
    pub const JOB: Self = Self(1 << 3);
    pub const JOBS: Self = Self(1 << 4);
    pub const MATRIX: Self = Self(1 << 5);
    pub const NEEDS: Self = Self(1 << 6);
    pub const RUNNER: Self = Self(1 << 7);
    pub const SECRETS: Self = Self(1 << 8);
    pub const STEPS: Self = Self(1 << 9);
    pub const STRATEGY: Self = Self(1 << 10);
    pub const VARS: Self = Self(1 << 11);

    pub const FN_ALWAYS: Self = Self(1 << 12);
    pub const FN_CANCELLED: Self = Self(1 << 13);
    pub const FN_FAILURE_0: Self = Self(1 << 14);
    pub const FN_FAILURE_VAR: Self = Self(1 << 15);
    pub const FN_HASH_FILES: Self = Self(1 << 16);
    pub const FN_SUCCESS_0: Self = Self(1 << 17);
    pub const FN_SUCCESS_VAR: Self = Self(1 << 18);

    pub const EMPTY: Self = Self(0);

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) != 0
    }

    /// Parses a single `context` entry from `workflow-v1.0.json`.
    pub fn from_schema_entry(entry: &str) -> Self {
        if let Some((name, args)) = entry.split_once('(') {
            let max_unbounded = args.contains("MAX");
            match name.to_ascii_lowercase_cow().as_ref() {
                "always" => Self::FN_ALWAYS,
                "cancelled" => Self::FN_CANCELLED,
                "failure" if max_unbounded => Self::FN_FAILURE_VAR,
                "failure" => Self::FN_FAILURE_0,
                "hashfiles" => Self::FN_HASH_FILES,
                "success" if max_unbounded => Self::FN_SUCCESS_VAR,
                "success" => Self::FN_SUCCESS_0,
                _ => Self::EMPTY,
            }
        } else {
            Self::context_flag(entry).unwrap_or(Self::EMPTY)
        }
    }

    /// Returns the bit flag for a named GitHub Actions context (case-insensitive).
    pub fn context_flag(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase_cow().as_ref() {
            "env" => Some(Self::ENV),
            "github" => Some(Self::GITHUB),
            "inputs" => Some(Self::INPUTS),
            "job" => Some(Self::JOB),
            "jobs" => Some(Self::JOBS),
            "matrix" => Some(Self::MATRIX),
            "needs" => Some(Self::NEEDS),
            "runner" => Some(Self::RUNNER),
            "secrets" => Some(Self::SECRETS),
            "steps" => Some(Self::STEPS),
            "strategy" => Some(Self::STRATEGY),
            "vars" => Some(Self::VARS),
            _ => None,
        }
    }

    /// Returns the allowed `(min, max)` argument bounds for an extension function if enabled here.
    pub fn extension_function_bounds(self, lower_name: &str) -> Option<(usize, usize)> {
        match lower_name {
            "always" if self.contains(Self::FN_ALWAYS) => Some((0, 0)),
            "cancelled" if self.contains(Self::FN_CANCELLED) => Some((0, 0)),
            "failure" if self.contains(Self::FN_FAILURE_VAR) => Some((0, usize::MAX)),
            "failure" if self.contains(Self::FN_FAILURE_0) => Some((0, 0)),
            "hashfiles" if self.contains(Self::FN_HASH_FILES) => Some((1, 255)),
            "success" if self.contains(Self::FN_SUCCESS_VAR) => Some((0, usize::MAX)),
            "success" if self.contains(Self::FN_SUCCESS_0) => Some((0, 0)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct DefinitionId(u16);

struct CompiledSchema {
    defs: Vec<CompiledDef>,
    root_id: DefinitionId,
    any_id: DefinitionId,
}

struct CompiledDef {
    kind: DefKind,
    context: AllowedMask,
    /// Flattened scalar definitions reachable directly or through nested one-of definitions.
    scalars: Box<[DefinitionId]>,
    /// Direct sequence member's item type, if any.
    sequence_item: Option<DefinitionId>,
    /// Direct mapping members (either self or direct members of a one-of).
    mappings: Box<[DefinitionId]>,
    /// Human-readable description of accepted kinds for diagnostics.
    description: String,
}

enum DefKind {
    Null,
    Boolean,
    Number,
    String(StringDef),
    Sequence { item_type: DefinitionId },
    Mapping(MappingDef),
    OneOf(Box<[DefinitionId]>),
}

#[derive(Default)]
struct StringDef {
    constant: Option<String>,
    ignore_case: bool,
    require_non_empty: bool,
}

impl StringDef {
    fn matches(&self, value: &str) -> bool {
        if let Some(constant) = &self.constant {
            if self.ignore_case {
                constant.eq_ignore_ascii_case(value)
            } else {
                constant == value
            }
        } else {
            !self.require_non_empty || !value.is_empty()
        }
    }
}

struct MappingDef {
    properties: Box<[(String, Property)]>,
    loose_key_type: Option<DefinitionId>,
    loose_value_type: Option<DefinitionId>,
}

impl MappingDef {
    fn property(&self, name: &str) -> Option<&Property> {
        self.properties
            .iter()
            .find_map(|(key, prop)| (key == name).then_some(prop))
    }
}

struct Property {
    type_id: DefinitionId,
    required: bool,
}

/// Intermediate string-keyed schema used only once while loading `workflow-v1.0.json`.
struct RawDefinition {
    kind: RawKind,
    context: AllowedMask,
}

enum RawKind {
    Null,
    Boolean,
    Number,
    String(StringDef),
    Sequence {
        item_type: String,
    },
    Mapping {
        properties: Vec<(String, RawProperty)>,
        loose_key_type: Option<String>,
        loose_value_type: Option<String>,
    },
    OneOf(Vec<String>),
}

struct RawProperty {
    type_name: String,
    required: bool,
}

impl CompiledSchema {
    fn from_json(source: &str) -> Option<Self> {
        let root: Value = serde_json::from_str(source).ok()?;
        let mut raw = FxHashMap::default();
        Self::insert_builtins(&mut raw);

        for (name, value) in root.get("definitions")?.as_object()? {
            let object = value.as_object()?;
            let mut context = AllowedMask::EMPTY;
            if let Some(items) = object.get("context").and_then(Value::as_array) {
                for item in items.iter().filter_map(Value::as_str) {
                    context = context.union(AllowedMask::from_schema_entry(item));
                }
            }

            let kind = if object.contains_key("null") {
                RawKind::Null
            } else if object.contains_key("boolean") {
                RawKind::Boolean
            } else if object.contains_key("number") {
                RawKind::Number
            } else if let Some(string) = object.get("string") {
                RawKind::String(StringDef {
                    constant: string
                        .get("constant")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    ignore_case: string
                        .get("ignore-case")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    require_non_empty: string
                        .get("require-non-empty")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
            } else if let Some(sequence) = object.get("sequence") {
                RawKind::Sequence {
                    item_type: sequence.get("item-type")?.as_str()?.to_owned(),
                }
            } else if let Some(mapping) = object.get("mapping") {
                let properties = mapping
                    .get("properties")
                    .and_then(Value::as_object)
                    .map_or_else(Vec::new, |props| {
                        props
                            .iter()
                            .filter_map(|(key, prop)| {
                                let prop = match prop {
                                    Value::String(type_name) => RawProperty {
                                        type_name: type_name.clone(),
                                        required: false,
                                    },
                                    Value::Object(obj) => RawProperty {
                                        type_name: obj.get("type")?.as_str()?.to_owned(),
                                        required: obj
                                            .get("required")
                                            .and_then(Value::as_bool)
                                            .unwrap_or(false),
                                    },
                                    _ => return None,
                                };
                                Some((key.clone(), prop))
                            })
                            .collect()
                    });
                let loose_key_type = mapping
                    .get("loose-key-type")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let loose_value_type = mapping
                    .get("loose-value-type")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                RawKind::Mapping {
                    properties,
                    loose_key_type,
                    loose_value_type,
                }
            } else if let Some(one_of) = object.get("one-of") {
                RawKind::OneOf(
                    one_of
                        .as_array()?
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_owned))
                        .collect(),
                )
            } else {
                let allowed = object.get("allowed-values")?;
                let mut members = Vec::new();
                for val in allowed.as_array()?.iter().filter_map(Value::as_str) {
                    let member = format!("{name}-{val}");
                    raw.insert(
                        member.clone(),
                        RawDefinition {
                            kind: RawKind::String(StringDef {
                                constant: Some(val.to_owned()),
                                ..StringDef::default()
                            }),
                            context: AllowedMask::EMPTY,
                        },
                    );
                    members.push(member);
                }
                RawKind::OneOf(members)
            };

            raw.insert(name.clone(), RawDefinition { kind, context });
        }

        Self::apply_overlay(&mut raw);
        Self::compile(raw)
    }

    fn insert_builtins(raw: &mut FxHashMap<String, RawDefinition>) {
        let plain = |kind| RawDefinition {
            kind,
            context: AllowedMask::EMPTY,
        };
        raw.insert("null".to_owned(), plain(RawKind::Null));
        raw.insert("boolean".to_owned(), plain(RawKind::Boolean));
        raw.insert("number".to_owned(), plain(RawKind::Number));
        raw.insert(
            "string".to_owned(),
            plain(RawKind::String(StringDef::default())),
        );
        raw.insert(
            "sequence".to_owned(),
            plain(RawKind::Sequence {
                item_type: ANY.to_owned(),
            }),
        );
        raw.insert(
            "mapping".to_owned(),
            plain(RawKind::Mapping {
                properties: Vec::new(),
                loose_key_type: Some("string".to_owned()),
                loose_value_type: Some(ANY.to_owned()),
            }),
        );
        raw.insert(
            ANY.to_owned(),
            plain(RawKind::OneOf(
                ["null", "boolean", "number", "string", "sequence", "mapping"]
                    .map(str::to_owned)
                    .to_vec(),
            )),
        );
    }

    /// Corrects the vendored schema where it contradicts GitHub's official docs and runner.
    /// Each entry is temporary and removable once upstream `actions/languageservices` catches up.
    fn apply_overlay(raw: &mut FxHashMap<String, RawDefinition>) {
        // Upstream `actions/languageservices` has `branch_protection_rule` as the constant on
        // `repository-dispatch-string`, while `actions/runner` has `repository_dispatch`.
        if let Some(RawDefinition {
            kind: RawKind::String(string),
            ..
        }) = raw.get_mut("repository-dispatch-string")
        {
            string.constant = Some("repository_dispatch".to_owned());
        }

        // `cache-mode` is documented for workflows, regular jobs, and reusable workflow jobs
        // (GitHub Docs `workflow-syntax.md`) but is not yet present in `workflow-v1.0.json`.
        let mut members = Vec::new();
        for value in ["read", "write", "write-only", "none"] {
            let member = format!("cache-mode-{value}");
            raw.insert(
                member.clone(),
                RawDefinition {
                    kind: RawKind::String(StringDef {
                        constant: Some(value.to_owned()),
                        ..StringDef::default()
                    }),
                    context: AllowedMask::EMPTY,
                },
            );
            members.push(member);
        }
        raw.insert(
            "cache-mode".to_owned(),
            RawDefinition {
                kind: RawKind::OneOf(members),
                context: AllowedMask::EMPTY,
            },
        );
        for owner in [
            "workflow-root",
            "workflow-root-strict",
            "job-factory",
            "workflow-job",
        ] {
            if let Some(RawDefinition {
                kind: RawKind::Mapping { properties, .. },
                ..
            }) = raw.get_mut(owner)
                && !properties.iter().any(|(key, _)| key == "cache-mode")
            {
                properties.push((
                    "cache-mode".to_owned(),
                    RawProperty {
                        type_name: "cache-mode".to_owned(),
                        required: false,
                    },
                ));
            }
        }
    }

    fn compile(raw: FxHashMap<String, RawDefinition>) -> Option<Self> {
        let mut names: Vec<String> = raw.keys().cloned().collect();
        names.sort_unstable();
        let ids: FxHashMap<&str, DefinitionId> = names
            .iter()
            .enumerate()
            .map(|(idx, name)| Some((name.as_str(), DefinitionId(u16::try_from(idx).ok()?))))
            .collect::<Option<_>>()?;

        let any_id = *ids.get(ANY)?;
        let root_id = *ids.get(ROOT_DEFINITION)?;
        let resolve = |name: &str| ids.get(name).copied().unwrap_or(any_id);

        let mut defs: Vec<CompiledDef> = names
            .iter()
            .map(|name| {
                let def = &raw[name];
                let kind = match &def.kind {
                    RawKind::Null => DefKind::Null,
                    RawKind::Boolean => DefKind::Boolean,
                    RawKind::Number => DefKind::Number,
                    RawKind::String(s) => DefKind::String(StringDef {
                        constant: s.constant.clone(),
                        ignore_case: s.ignore_case,
                        require_non_empty: s.require_non_empty,
                    }),
                    RawKind::Sequence { item_type } => DefKind::Sequence {
                        item_type: resolve(item_type),
                    },
                    RawKind::Mapping {
                        properties,
                        loose_key_type,
                        loose_value_type,
                    } => DefKind::Mapping(MappingDef {
                        properties: properties
                            .iter()
                            .map(|(k, p)| {
                                (
                                    k.clone(),
                                    Property {
                                        type_id: resolve(&p.type_name),
                                        required: p.required,
                                    },
                                )
                            })
                            .collect(),
                        loose_key_type: loose_key_type.as_deref().map(resolve),
                        loose_value_type: loose_value_type.as_deref().map(resolve),
                    }),
                    RawKind::OneOf(members) => {
                        DefKind::OneOf(members.iter().map(|m| resolve(m)).collect())
                    }
                };
                CompiledDef {
                    kind,
                    context: def.context,
                    scalars: Box::default(),
                    sequence_item: None,
                    mappings: Box::default(),
                    description: String::new(),
                }
            })
            .collect();

        let count = defs.len();
        for idx in 0..count {
            let id = DefinitionId(idx as u16);
            let mut scalars = Vec::new();
            collect_scalars(&defs, id, &mut scalars);

            let sequence_item = direct_member_ids(&defs, id).into_iter().find_map(|member| {
                match &defs[member.0 as usize].kind {
                    DefKind::Sequence { item_type } => Some(*item_type),
                    _ => None,
                }
            });

            let mappings: Box<[DefinitionId]> = direct_member_ids(&defs, id)
                .into_iter()
                .filter(|member| matches!(defs[member.0 as usize].kind, DefKind::Mapping(_)))
                .collect();

            let description = describe_def(&defs, id);

            defs[idx].scalars = scalars.into_boxed_slice();
            defs[idx].sequence_item = sequence_item;
            defs[idx].mappings = mappings;
            defs[idx].description = description;
        }

        Some(Self {
            defs,
            root_id,
            any_id,
        })
    }

    #[inline]
    fn get(&self, id: DefinitionId) -> &CompiledDef {
        &self.defs[id.0 as usize]
    }

    #[inline]
    fn mapping(&self, id: DefinitionId) -> &MappingDef {
        match &self.defs[id.0 as usize].kind {
            DefKind::Mapping(mapping) => mapping,
            _ => unreachable!("mapping ID always refers to a MappingDef"),
        }
    }
}

fn direct_member_ids(defs: &[CompiledDef], id: DefinitionId) -> Vec<DefinitionId> {
    match &defs[id.0 as usize].kind {
        DefKind::OneOf(members) => members.to_vec(),
        _ => vec![id],
    }
}

fn collect_scalars(defs: &[CompiledDef], id: DefinitionId, result: &mut Vec<DefinitionId>) {
    match &defs[id.0 as usize].kind {
        DefKind::Null | DefKind::Boolean | DefKind::Number | DefKind::String(_) => {
            result.push(id);
        }
        DefKind::OneOf(members) => {
            for &member in members {
                collect_scalars(defs, member, result);
            }
        }
        DefKind::Sequence { .. } | DefKind::Mapping(_) => {}
    }
}

fn describe_def(defs: &[CompiledDef], id: DefinitionId) -> String {
    let mut kinds = Vec::new();
    let mut push = |kind: &'static str| {
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    };
    for member in direct_member_ids(defs, id) {
        match &defs[member.0 as usize].kind {
            DefKind::Null => push("nothing"),
            DefKind::Boolean => push("a boolean"),
            DefKind::Number => push("a number"),
            DefKind::String(StringDef {
                require_non_empty: true,
                ..
            }) => push("a non-empty string"),
            DefKind::String(_) => push("a string"),
            DefKind::Sequence { .. } => push("a sequence"),
            DefKind::Mapping(_) => push("a mapping"),
            DefKind::OneOf(_) => push("a value"),
        }
    }
    match kinds.as_slice() {
        [] => "a different value".to_owned(),
        [only] => (*only).to_owned(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// Inline stack buffer for mapping candidates (workflow schema `one-of`s have at most 6 mapping
/// members), avoiding a heap allocation per YAML mapping.
struct CandidateSet {
    inline: [DefinitionId; 8],
    len: usize,
    overflow: Vec<DefinitionId>,
}

impl CandidateSet {
    fn from_slice(ids: &[DefinitionId]) -> Self {
        if ids.len() <= 8 {
            let mut inline = [DefinitionId(0); 8];
            inline[..ids.len()].copy_from_slice(ids);
            Self {
                inline,
                len: ids.len(),
                overflow: Vec::new(),
            }
        } else {
            Self {
                inline: [DefinitionId(0); 8],
                len: 0,
                overflow: ids.to_vec(),
            }
        }
    }

    #[inline]
    fn as_slice(&self) -> &[DefinitionId] {
        if self.overflow.is_empty() {
            &self.inline[..self.len]
        } else {
            &self.overflow
        }
    }

    #[inline]
    fn len(&self) -> usize {
        self.as_slice().len()
    }

    fn retain(&mut self, mut predicate: impl FnMut(DefinitionId) -> bool) {
        if self.overflow.is_empty() {
            let mut write = 0;
            for read in 0..self.len {
                let id = self.inline[read];
                if predicate(id) {
                    self.inline[write] = id;
                    write += 1;
                }
            }
            self.len = write;
        } else {
            self.overflow.retain(|&id| predicate(id));
        }
    }
}

/// Tracks seen mapping keys case-insensitively without allocating `String`s for typical small
/// mappings (<= 8 entries), spilling to a hash map for larger mappings.
struct SeenKeys<'a> {
    inline: [&'a str; 8],
    len: usize,
    large: Option<FxHashMap<String, &'a str>>,
}

impl<'a> SeenKeys<'a> {
    fn new(hint: usize) -> Self {
        Self {
            inline: [""; 8],
            len: 0,
            large: (hint > 8)
                .then(|| FxHashMap::with_capacity_and_hasher(hint, Default::default())),
        }
    }

    /// Inserts `key` if unseen case-insensitively, or returns the earlier spelling when present.
    fn insert(&mut self, key: &'a str) -> Option<&'a str> {
        if let Some(map) = &mut self.large {
            let lower = key.to_ascii_lowercase_cow();
            if let Some(&existing) = map.get(lower.as_ref()) {
                return Some(existing);
            }
            map.insert(lower.into_owned(), key);
            return None;
        }
        for &existing in &self.inline[..self.len] {
            if existing.eq_ignore_ascii_case(key) {
                return Some(existing);
            }
        }
        if self.len < 8 {
            self.inline[self.len] = key;
            self.len += 1;
            return None;
        }
        let mut map = FxHashMap::with_capacity_and_hasher(16, Default::default());
        for &existing in &self.inline[..self.len] {
            map.insert(existing.to_ascii_lowercase_cow().into_owned(), existing);
        }
        map.insert(key.to_ascii_lowercase_cow().into_owned(), key);
        self.large = Some(map);
        None
    }

    fn contains_ignore_ascii_case(&self, key: &str) -> bool {
        if let Some(map) = &self.large {
            map.contains_key(key.to_ascii_lowercase_cow().as_ref())
        } else {
            self.inline[..self.len]
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(key))
        }
    }
}

/// One step of the path from the workflow root to a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathSegment<'a> {
    Key(&'a str),
    Index(usize),
}

/// A string value or key that contains expressions, with the contexts available to it.
#[derive(Debug)]
pub struct ExpressionSite<'a> {
    pub text: &'a str,
    pub range: TextRange,
    pub path: Vec<PathSegment<'a>>,
    pub allowed: AllowedMask,
    /// Whether the value is an `if` condition, whose text is an expression without `${{ }}`.
    pub is_condition: bool,
}

/// Validates `root` against the workflow schema and collects the expressions it contains.
pub fn validate<'a>(
    root: &'a SpannedNode,
    issues: &mut Vec<WorkflowIssue>,
) -> Vec<ExpressionSite<'a>> {
    let schema = &*WORKFLOW_SCHEMA;
    let mut reader = Reader {
        schema,
        issues,
        sites: Vec::new(),
        path: Vec::new(),
    };
    if root.is_null() {
        reader.issues.push(WorkflowIssue::new(
            root.range,
            "The workflow file is empty.",
            "Add `on` and `jobs` to define a GitHub Actions workflow.",
        ));
        return reader.sites;
    }
    let root_info = DefInfo {
        id: schema.root_id,
        allowed: schema.get(schema.root_id).context,
    };
    reader.read_value(root, root_info, root.range);
    reader.sites
}

#[derive(Clone, Copy)]
struct DefInfo {
    id: DefinitionId,
    allowed: AllowedMask,
}

struct Reader<'i, 'a> {
    schema: &'static CompiledSchema,
    issues: &'i mut Vec<WorkflowIssue>,
    sites: Vec<ExpressionSite<'a>>,
    path: Vec<PathSegment<'a>>,
}

impl<'a> Reader<'_, 'a> {
    #[inline]
    fn child(&self, parent: DefInfo, id: DefinitionId) -> DefInfo {
        DefInfo {
            id,
            allowed: parent.allowed.union(self.schema.get(id).context),
        }
    }

    fn read_value(&mut self, node: &'a SpannedNode, info: DefInfo, anchor: TextRange) {
        match &node.kind {
            NodeKind::Invalid => {}
            NodeKind::Str(text) if text.text().contains("${{") => {
                // Both GitHub readers (`TemplateReader.cs` and `template-reader.ts`) unescape a
                // standalone string-literal expression such as `${{ 'sh {0}' }}` into a plain
                // string before checking whether expressions are allowed in this field.
                if let Some(unescaped) = unescape_literal_expression(text.text()) {
                    self.validate_scalar_text(&unescaped, ScalarKind::Str, node.range, info);
                } else {
                    self.read_expression(text.text(), node.range, info);
                }
            }
            // The runner accepts an empty value for nested mappings under `on:` (such as
            // `on: { workflow_dispatch: }` or `on: { workflow_dispatch: { inputs: } }`),
            // while top-level `on:` itself cannot be null.
            NodeKind::Null
                if self.path.len() >= 2
                    && matches!(self.path.first(), Some(PathSegment::Key("on")))
                    && !self.schema.get(info.id).mappings.is_empty() => {}
            NodeKind::Null | NodeKind::Bool(_) | NodeKind::Number(_) | NodeKind::Str(_) => {
                self.validate_scalar(node, info);
            }
            NodeKind::Seq(items) => {
                let Some(item_type) = self.schema.get(info.id).sequence_item else {
                    self.unexpected_kind(node, info);
                    return;
                };
                let item_info = self.child(info, item_type);
                for (index, item) in items.iter().enumerate() {
                    self.path.push(PathSegment::Index(index));
                    self.read_value(item, item_info, item.range);
                    self.path.pop();
                }
            }
            NodeKind::Map(entries) => {
                let mapping_ids = &self.schema.get(info.id).mappings;
                if mapping_ids.is_empty() {
                    self.unexpected_kind(node, info);
                } else if mapping_ids.len() > 1
                    || !self.schema.mapping(mapping_ids[0]).properties.is_empty()
                    || self.schema.mapping(mapping_ids[0]).loose_key_type.is_none()
                {
                    self.read_mapping_with_properties(entries, info, mapping_ids, anchor);
                } else {
                    self.read_loose_mapping(entries, info, mapping_ids[0]);
                }
            }
        }
    }

    fn read_expression(&mut self, text: &'a str, range: TextRange, info: DefInfo) {
        if text.len() > MAX_EXPRESSION_LENGTH {
            self.issues.push(WorkflowIssue::new(
                range,
                format!(
                    "This value exceeds GitHub's maximum expression length of {MAX_EXPRESSION_LENGTH} characters."
                ),
                "Move the content into a script file or split it across steps.",
            ));
        }
        if let Some(directive_error) = check_embedded_insert_directive(text) {
            self.issues.push(WorkflowIssue::new(
                range,
                directive_error,
                "Use `${{ insert }}` only as a standalone mapping key.",
            ));
            return;
        }
        if info.allowed.is_empty() {
            self.issues.push(WorkflowIssue::new(
                range,
                "Expressions are not allowed in this field.",
                "GitHub evaluates this field before any context is available. Replace the `${{ }}` expression with a literal value.",
            ));
            return;
        }
        self.sites.push(ExpressionSite {
            text,
            range,
            path: self.path.clone(),
            allowed: info.allowed,
            is_condition: false,
        });
    }

    /// Handles a mapping key that contains an expression. Returns `true` when the key was one.
    fn read_expression_key(
        &mut self,
        key: &'a SpannedKey,
        value: &'a SpannedNode,
        info: DefInfo,
        value_info: DefInfo,
    ) -> bool {
        let text = key.text.text();
        if !text.contains("${{") {
            return false;
        }
        if is_standalone_insert_directive(text) {
            if info.allowed.is_empty() {
                self.issues.push(WorkflowIssue::new(
                    key.range,
                    "Expressions are not allowed in this field.",
                    "Remove the `${{ insert }}` directive or move it into a mapping that accepts expressions.",
                ));
                return true;
            }
            self.read_value(value, value_info, key.range);
            return true;
        }
        self.read_expression(text, key.range, info);
        if !info.allowed.is_empty() {
            self.read_value(value, value_info, key.range);
        }
        true
    }

    /// Reports a key that only differs in case from an earlier one. Exact duplicates are left to
    /// `noDuplicateMapKeys`. Returns `true` when `key` duplicates an earlier key.
    fn check_duplicate_key(&mut self, key: &'a SpannedKey, seen: &mut SeenKeys<'a>) -> bool {
        let text = key.text.text();
        if text.is_empty() {
            return false;
        }
        if let Some(previous) = seen.insert(text) {
            if previous != text {
                self.issues.push(WorkflowIssue::new(
                    key.range,
                    format!("`{text}` is already defined as `{previous}`."),
                    "GitHub compares these keys case-insensitively. Remove or rename one of them.",
                ));
            }
            return true;
        }
        false
    }

    fn read_mapping_with_properties(
        &mut self,
        entries: &'a [(SpannedKey, SpannedNode)],
        info: DefInfo,
        initial_candidates: &[DefinitionId],
        anchor: TextRange,
    ) {
        let mut candidates = CandidateSet::from_slice(initial_candidates);
        let any_info = self.child(info, self.schema.any_id);
        let mut seen = SeenKeys::new(entries.len());
        let mut has_expression_key = false;

        for (key, value) in entries {
            if self.read_expression_key(key, value, info, any_info) {
                has_expression_key = true;
                continue;
            }
            if self.check_duplicate_key(key, &mut seen) {
                continue;
            }
            let name = key.text.text();

            if let Some(property) = self.match_property(&mut candidates, name) {
                let child = self.child(info, property.type_id);
                self.path.push(PathSegment::Key(name));
                if name == "if" {
                    self.read_condition(value, child);
                } else {
                    self.read_value(value, child, key.range);
                }
                self.path.pop();
                continue;
            }

            if let Some((loose_key, loose_value)) = candidates.as_slice().iter().find_map(|&id| {
                let mapping = self.schema.mapping(id);
                mapping.loose_key_type.zip(mapping.loose_value_type)
            }) {
                let key_info = self.child(info, loose_key);
                self.validate_key(key, key_info);
                let value_info = self.child(info, loose_value);
                self.path.push(PathSegment::Key(name));
                self.read_value(value, value_info, key.range);
                self.path.pop();
                continue;
            }

            let mut allowed: Vec<_> = candidates
                .as_slice()
                .iter()
                .flat_map(|&id| {
                    self.schema
                        .mapping(id)
                        .properties
                        .iter()
                        .map(|(k, _)| k.as_str())
                })
                .collect::<FxHashSet<_>>()
                .into_iter()
                .collect();
            allowed.sort_unstable();
            self.issues.push(WorkflowIssue::new(
                key.range,
                format!("Unexpected key `{name}`."),
                format!("Allowed keys here: {}.", backticked(&allowed)),
            ));
        }

        if candidates.len() > 1 {
            let mut counts: FxHashMap<&str, usize> = FxHashMap::default();
            for &id in candidates.as_slice() {
                for (key, _) in &self.schema.mapping(id).properties {
                    *counts.entry(key.as_str()).or_default() += 1;
                }
            }
            let mut distinguishing: Vec<_> = counts
                .into_iter()
                .filter_map(|(key, count)| (count == 1).then_some(key))
                .collect();
            distinguishing.sort_unstable();
            self.issues.push(WorkflowIssue::new(
                anchor,
                "This mapping matches more than one kind of entry.",
                format!(
                    "Add one of these keys to say which one you mean: {}.",
                    backticked(&distinguishing)
                ),
            ));
        } else if !has_expression_key && let Some(&only) = candidates.as_slice().first() {
            for (property_name, property) in &self.schema.mapping(only).properties {
                if property.required && !seen.contains_ignore_ascii_case(property_name) {
                    self.issues.push(WorkflowIssue::new(
                        anchor,
                        format!("Missing required key `{property_name}`."),
                        format!("Add `{property_name}` to this mapping."),
                    ));
                }
            }
        }
    }

    /// Returns the property `name` from the candidates that define it, and drops the candidates
    /// that don't.
    fn match_property(
        &self,
        candidates: &mut CandidateSet,
        name: &str,
    ) -> Option<&'static Property> {
        let property = candidates
            .as_slice()
            .iter()
            .rev()
            .find_map(|&id| self.schema.mapping(id).property(name))?;
        candidates.retain(|id| self.schema.mapping(id).property(name).is_some());
        Some(property)
    }

    fn read_loose_mapping(
        &mut self,
        entries: &'a [(SpannedKey, SpannedNode)],
        info: DefInfo,
        mapping_id: DefinitionId,
    ) {
        let mapping = self.schema.mapping(mapping_id);
        let key_info = mapping.loose_key_type.map(|id| self.child(info, id));
        let value_info = mapping.loose_value_type.map(|id| self.child(info, id));
        let expr_value_info = value_info.unwrap_or_else(|| self.child(info, self.schema.any_id));
        let mut seen = SeenKeys::new(entries.len());

        for (key, value) in entries {
            if self.read_expression_key(key, value, info, expr_value_info)
                || self.check_duplicate_key(key, &mut seen)
            {
                continue;
            }
            if let Some(key_info) = key_info {
                self.validate_key(key, key_info);
            }
            if let Some(value_info) = value_info {
                self.path.push(PathSegment::Key(key.text.text()));
                self.read_value(value, value_info, key.range);
                self.path.pop();
            }
        }
    }

    /// Reads an `if` value: a bare string is an expression, as are `${{ }}` strings.
    fn read_condition(&mut self, value: &'a SpannedNode, info: DefInfo) {
        match &value.kind {
            NodeKind::Str(text) => {
                if text.text().len() > MAX_EXPRESSION_LENGTH {
                    self.issues.push(WorkflowIssue::new(
                        value.range,
                        format!(
                            "This value exceeds GitHub's maximum expression length of {MAX_EXPRESSION_LENGTH} characters."
                        ),
                        "Shorten the condition expression.",
                    ));
                }
                self.sites.push(ExpressionSite {
                    text: text.text(),
                    range: value.range,
                    path: self.path.clone(),
                    allowed: info.allowed,
                    is_condition: true,
                });
            }
            _ => self.read_value(value, info, value.range),
        }
    }

    fn validate_key(&mut self, key: &SpannedKey, info: DefInfo) {
        self.validate_scalar_text(key.text.text(), ScalarKind::Str, key.range, info);
    }

    fn validate_scalar(&mut self, node: &SpannedNode, info: DefInfo) {
        let (text, kind) = match &node.kind {
            NodeKind::Null => ("", ScalarKind::Null),
            NodeKind::Bool(true) => ("true", ScalarKind::Bool),
            NodeKind::Bool(false) => ("false", ScalarKind::Bool),
            NodeKind::Number(text) => (text.text(), ScalarKind::Number),
            NodeKind::Str(text) => (text.text(), ScalarKind::Str),
            NodeKind::Seq(_) | NodeKind::Map(_) | NodeKind::Invalid => return,
        };
        self.validate_scalar_text(text, kind, node.range, info);
    }

    fn validate_scalar_text(
        &mut self,
        text: &str,
        kind: ScalarKind,
        range: TextRange,
        info: DefInfo,
    ) {
        let scalars = &self.schema.get(info.id).scalars;

        let matches_kind = scalars.iter().any(|&id| {
            matches!(
                (&self.schema.get(id).kind, kind),
                (DefKind::Null, ScalarKind::Null)
                    | (DefKind::Boolean, ScalarKind::Bool)
                    | (DefKind::Number, ScalarKind::Number)
            ) || matches!(
                (&self.schema.get(id).kind, kind),
                (DefKind::String(string), ScalarKind::Str) if string.matches(text)
            )
        });
        if matches_kind {
            return;
        }

        // A non-string scalar is accepted wherever its text is an acceptable string.
        let matches_as_string = kind != ScalarKind::Str
            && scalars.iter().any(|&id| {
                matches!(&self.schema.get(id).kind, DefKind::String(string) if string.matches(text))
            });
        if matches_as_string {
            return;
        }

        let constants: Vec<_> = scalars
            .iter()
            .filter_map(|&id| match &self.schema.get(id).kind {
                DefKind::String(StringDef {
                    constant: Some(constant),
                    ..
                }) => Some(constant.as_str()),
                _ => None,
            })
            .collect();
        let advice = if constants.is_empty() {
            format!("Expected {}.", self.schema.get(info.id).description)
        } else {
            format!("Expected one of: {}.", backticked(&constants))
        };
        self.issues.push(WorkflowIssue::new(
            range,
            format!("Unexpected value `{text}`."),
            advice,
        ));
    }

    fn unexpected_kind(&mut self, node: &SpannedNode, info: DefInfo) {
        self.issues.push(WorkflowIssue::new(
            node.range,
            format!("Unexpected {} here.", node.kind_name()),
            format!("Expected {}.", self.schema.get(info.id).description),
        ));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScalarKind {
    Null,
    Bool,
    Number,
    Str,
}

/// If `text` is a single standalone `${{ '...' }}` expression whose body is purely a single-quoted
/// string literal, returns the unescaped string content. Matches GitHub's `getExpressionString`.
fn unescape_literal_expression(text: &str) -> Option<String> {
    let inner = text.strip_prefix("${{")?.strip_suffix("}}")?.trim();
    if !inner.starts_with('\'') || !inner.ends_with('\'') || inner.len() < 2 {
        return None;
    }
    let mut result = String::with_capacity(inner.len() - 2);
    let mut in_string = false;
    let bytes = inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\'' {
            in_string = !in_string;
            if in_string && i != 0 {
                result.push('\'');
            }
            i += 1;
        } else if !in_string {
            return None;
        } else {
            let ch = inner[i..].chars().next()?;
            result.push(ch);
            i += ch.len_utf8();
        }
    }
    (!in_string).then_some(result)
}

/// Returns `true` when the entire key is `${{ insert }}`.
fn is_standalone_insert_directive(text: &str) -> bool {
    text.trim()
        .strip_prefix("${{")
        .and_then(|rest| rest.strip_suffix("}}"))
        .is_some_and(|inner| inner.trim() == "insert")
}

/// Checks for invalid uses of the `${{ insert }}` directive in a value string (either standalone
/// in a value position or embedded inside a larger string).
fn check_embedded_insert_directive(text: &str) -> Option<&'static str> {
    let mut cursor = 0;
    while let Some(rel) = text[cursor..].find("${{") {
        let open = cursor + rel;
        let body_start = open + 3;
        let close = find_closing_braces(text, body_start)?;
        let inner = text[body_start..close].trim();
        let is_insert = inner == "insert"
            || inner
                .strip_prefix("insert")
                .is_some_and(|rest| rest.starts_with(char::is_whitespace));
        if is_insert {
            let entire_value = open == 0 && close + 2 == text.len();
            return Some(if entire_value {
                "The `insert` directive can only be used as a mapping key."
            } else {
                "The `insert` directive cannot be embedded inside a string."
            });
        }
        cursor = close + 2;
    }
    None
}

fn find_closing_braces(text: &str, start: usize) -> Option<usize> {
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

fn backticked(items: &[&str]) -> String {
    items
        .iter()
        .map(|item| format!("`{item}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
