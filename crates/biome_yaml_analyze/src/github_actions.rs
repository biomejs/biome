use biome_deserialize::yaml::deserialize_from_yaml_ast;
use biome_deserialize::{
    Deserializable, DeserializableTypes, DeserializableValue, DeserializationContext,
    DeserializationVisitor, MapMembers, Text, TextNumber, TextRange,
};
use biome_deserialize_macros::Deserializable;
use biome_yaml_syntax::YamlRoot;
use camino::Utf8Path;
use rustc_hash::FxHashMap;

/// Returns `true` if `path` is a YAML file directly inside a `.github/workflows` directory.
pub fn is_github_workflow(path: &Utf8Path) -> bool {
    if !matches!(path.extension(), Some("yml" | "yaml")) {
        return false;
    }
    let mut ancestors = path.ancestors().skip(1).filter_map(Utf8Path::file_name);
    ancestors.next() == Some("workflows") && ancestors.next() == Some(".github")
}

/// Returns `true` if `path` is a GitHub action metadata file, named `action.yml` or `action.yaml`.
pub fn is_github_action(path: &Utf8Path) -> bool {
    matches!(path.file_name(), Some("action.yml" | "action.yaml"))
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub struct Workflow {
    pub name: WorkflowName,
    #[deserializable(rename = "run-name")]
    pub run_name: Option<String>,
    pub on: Option<WorkflowTriggers>,
    pub env: Option<FxHashMap<String, Scalar>>,
    pub permissions: Option<Permissions>,
    pub jobs: Option<Jobs>,
}

impl Workflow {
    pub fn from_root(root: &YamlRoot) -> Option<Self> {
        deserialize_from_yaml_ast(root, "").into_deserialized()
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub struct CompositeAction {
    pub runs: Option<ActionRuns>,
}

impl CompositeAction {
    pub fn from_root(root: &YamlRoot) -> Option<Self> {
        deserialize_from_yaml_ast(root, "").into_deserialized()
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub struct ActionRuns {
    pub using: Option<String>,
    pub steps: Option<Steps>,
}

#[derive(Debug, Default)]
pub enum WorkflowName {
    #[default]
    Missing,
    /// The value is `null`, a number, or a boolean, so it can't be used as a name.
    NotString(TextRange),
    Named {
        text: String,
        range: TextRange,
    },
}

impl Deserializable for WorkflowName {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, WorkflowNameVisitor, name)
    }
}

struct WorkflowNameVisitor;

impl<S> DeserializationVisitor<S> for WorkflowNameVisitor {
    type Output = WorkflowName;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::NULL
        .union(DeserializableTypes::BOOL)
        .union(DeserializableTypes::NUMBER)
        .union(DeserializableTypes::STR);

    fn visit_null(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(WorkflowName::NotString(range))
    }

    fn visit_bool(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        _value: bool,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(WorkflowName::NotString(range))
    }

    fn visit_number(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        _value: TextNumber,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(WorkflowName::NotString(range))
    }

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(WorkflowName::Named {
            text: value.text().to_string(),
            range,
        })
    }

    fn visit_array(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        _items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(WorkflowName::NotString(range))
    }

    fn visit_map(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        _members: &mut MapMembers<'_, S>,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(WorkflowName::NotString(range))
    }
}

#[derive(Debug, Default)]
pub struct Jobs(pub Vec<JobEntry>);

impl Jobs {
    pub fn get(&self, id: &str) -> Option<&Job> {
        self.0
            .iter()
            .find_map(|entry| (entry.id == id).then_some(&entry.job))
    }
}

#[derive(Debug)]
pub struct JobEntry {
    pub id: String,
    pub range: TextRange,
    pub job: Job,
}

impl Deserializable for Jobs {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, JobsVisitor, name)
    }
}

struct JobsVisitor;

impl<S> DeserializationVisitor<S> for JobsVisitor {
    type Output = Jobs;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::MAP;

    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let mut jobs = Vec::new();
        for (key, value) in members.flatten() {
            let Some(id) = Text::deserialize(ctx, &key, "") else {
                continue;
            };
            let Some(job) = Job::deserialize(ctx, &value, &id) else {
                continue;
            };
            jobs.push(JobEntry {
                id: id.text().to_string(),
                range: key.range(),
                job,
            });
        }
        Some(Jobs(jobs))
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub struct Job {
    pub name: WorkflowName,
    #[deserializable(rename = "runs-on")]
    pub runs_on: Option<RunsOn>,
    pub needs: Option<OneOrMany>,
    pub r#if: Option<Condition>,
    pub env: Option<FxHashMap<String, Scalar>>,
    pub permissions: Option<Permissions>,
    pub uses: Option<UseReference>,
    pub with: Option<FxHashMap<String, Scalar>>,
    pub steps: Option<Steps>,
}

#[derive(Debug)]
pub enum Permissions {
    /// A wildcard such as `write-all` or `read-all`.
    Wildcard { value: String, range: TextRange },
    /// A map from a scope, such as `contents`, to its access level, such as `read`.
    Scopes {
        scopes: FxHashMap<String, String>,
        range: TextRange,
    },
}

impl Deserializable for Permissions {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, PermissionsVisitor, name)
    }
}

struct PermissionsVisitor;

impl<S> DeserializationVisitor<S> for PermissionsVisitor {
    type Output = Permissions;
    const EXPECTED_TYPE: DeserializableTypes =
        DeserializableTypes::STR.union(DeserializableTypes::MAP);

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(Permissions::Wildcard {
            value: value.text().to_string(),
            range,
        })
    }

    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let mut scopes = FxHashMap::default();
        for (key, value) in members.flatten() {
            let Some(scope) = Text::deserialize(ctx, &key, "") else {
                continue;
            };
            let Some(access) = String::deserialize(ctx, &value, &scope) else {
                continue;
            };
            scopes.insert(scope.text().to_string(), access);
        }
        Some(Permissions::Scopes { scopes, range })
    }
}

#[derive(Debug, Default)]
pub struct Steps(pub Vec<StepEntry>);

#[derive(Debug)]
pub struct StepEntry {
    pub range: TextRange,
    pub step: Step,
}

impl Deserializable for Steps {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, StepsVisitor, name)
    }
}

struct StepsVisitor;

impl<S> DeserializationVisitor<S> for StepsVisitor {
    type Output = Steps;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::ARRAY;

    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let mut steps = Vec::with_capacity(items.len());
        for (index, item) in items.enumerate() {
            let Some(item) = item else {
                continue;
            };
            let range = item.range();
            ctx.enter_index(index, range);
            let step = Step::deserialize(ctx, &item, "");
            ctx.exit_index();
            steps.extend(step.map(|step| StepEntry { range, step }));
        }
        Some(Steps(steps))
    }
}

#[derive(Debug, Default, Deserializable)]
#[deserializable(unknown_fields = "allow")]
pub struct Step {
    pub id: Option<String>,
    pub name: WorkflowName,
    pub r#if: Option<Condition>,
    pub uses: Option<UseReference>,
    pub run: Option<String>,
    pub shell: Option<String>,
    #[deserializable(rename = "working-directory")]
    pub working_directory: Option<String>,
    pub with: Option<FxHashMap<String, Scalar>>,
    pub env: Option<FxHashMap<String, Scalar>>,
}

#[derive(Debug)]
pub struct UseReference {
    pub text: String,
    pub range: TextRange,
}

impl Deserializable for UseReference {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        let range = value.range();
        let text = Text::deserialize(ctx, value, name)?;
        Some(Self {
            text: text.text().to_string(),
            range,
        })
    }
}

/// A null, boolean, number, or string.
#[derive(Debug, PartialEq)]
pub enum Scalar {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
}

impl Deserializable for Scalar {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, ScalarVisitor, name)
    }
}

struct ScalarVisitor;

impl<S> DeserializationVisitor<S> for ScalarVisitor {
    type Output = Scalar;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::NULL
        .union(DeserializableTypes::BOOL)
        .union(DeserializableTypes::NUMBER)
        .union(DeserializableTypes::STR);

    fn visit_null(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(Scalar::Null)
    }

    fn visit_bool(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: bool,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(Scalar::Bool(value))
    }

    fn visit_number(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: TextNumber,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        value.parse().ok().map(Scalar::Number)
    }

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(Scalar::String(value.text().to_string()))
    }
}

/// The `if` of a job or a step: a boolean, or a string holding an expression such as
/// `github.ref == 'refs/heads/main'`.
#[derive(Debug, PartialEq)]
pub enum Condition {
    Bool(bool),
    Expression(String),
}

impl Deserializable for Condition {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, ConditionVisitor, name)
    }
}

struct ConditionVisitor;

impl<S> DeserializationVisitor<S> for ConditionVisitor {
    type Output = Condition;
    const EXPECTED_TYPE: DeserializableTypes =
        DeserializableTypes::BOOL.union(DeserializableTypes::STR);

    fn visit_bool(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: bool,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(Condition::Bool(value))
    }

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(Condition::Expression(value.text().to_string()))
    }
}

/// A string or a list of strings, such as `needs: build` or `needs: [build, lint]`.
/// Items of a list that aren't strings are skipped.
#[derive(Debug, PartialEq)]
pub struct OneOrMany(pub Vec<String>);

impl Deserializable for OneOrMany {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, OneOrManyVisitor, name)
    }
}

struct OneOrManyVisitor;

impl<S> DeserializationVisitor<S> for OneOrManyVisitor {
    type Output = OneOrMany;
    const EXPECTED_TYPE: DeserializableTypes =
        DeserializableTypes::STR.union(DeserializableTypes::ARRAY);

    fn visit_str(
        self,
        _ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        Some(OneOrMany(vec![value.text().to_string()]))
    }

    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let mut result = Vec::with_capacity(items.len());
        for (index, item) in items.enumerate() {
            let Some(item) = item else {
                continue;
            };
            ctx.enter_index(index, item.range());
            let deserialized = String::deserialize(ctx, &item, "");
            ctx.exit_index();
            result.extend(deserialized);
        }
        Some(OneOrMany(result))
    }
}

/// The `runs-on` key of a job: a label, a list of labels, or a runner group
/// with optional labels.
#[derive(Debug, Default, PartialEq)]
pub struct RunsOn {
    pub group: Option<String>,
    pub labels: Vec<String>,
}

impl Deserializable for RunsOn {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, RunsOnVisitor, name)
    }
}

struct RunsOnVisitor;

impl<S> DeserializationVisitor<S> for RunsOnVisitor {
    type Output = RunsOn;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::STR
        .union(DeserializableTypes::ARRAY)
        .union(DeserializableTypes::MAP);

    fn visit_str(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        let labels = OneOrManyVisitor.visit_str(ctx, value, range, name)?;
        Some(RunsOn {
            group: None,
            labels: labels.0,
        })
    }

    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        let labels = OneOrManyVisitor.visit_array(ctx, items, range, name)?;
        Some(RunsOn {
            group: None,
            labels: labels.0,
        })
    }

    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let mut result = RunsOn::default();
        for (key, value) in members.flatten() {
            let Some(key_text) = Text::deserialize(ctx, &key, "") else {
                continue;
            };
            match key_text.text() {
                "group" => result.group = Deserializable::deserialize(ctx, &value, &key_text),
                "labels" => {
                    result.labels = OneOrMany::deserialize(ctx, &value, &key_text)
                        .map_or_default(|labels| labels.0);
                }
                _ => {}
            }
        }
        Some(result)
    }
}

/// The names of the events listed in the `on` key of a workflow. The configuration
/// of each event, such as its branch filters, is ignored.
#[derive(Debug, PartialEq)]
pub struct WorkflowTriggers(pub Vec<String>);

impl Deserializable for WorkflowTriggers {
    fn deserialize<V: DeserializableValue>(
        ctx: &mut dyn DeserializationContext<State = V::State>,
        value: &V,
        name: &str,
    ) -> Option<Self> {
        value.deserialize(ctx, WorkflowTriggersVisitor, name)
    }
}

struct WorkflowTriggersVisitor;

impl<S> DeserializationVisitor<S> for WorkflowTriggersVisitor {
    type Output = WorkflowTriggers;
    const EXPECTED_TYPE: DeserializableTypes = DeserializableTypes::STR
        .union(DeserializableTypes::ARRAY)
        .union(DeserializableTypes::MAP);

    fn visit_str(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        value: Text,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        OneOrManyVisitor
            .visit_str(ctx, value, range, name)
            .map(|events| WorkflowTriggers(events.0))
    }

    fn visit_array(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        items: &mut dyn ExactSizeIterator<Item = Option<Box<dyn DeserializableValue<State = S>>>>,
        range: TextRange,
        name: &str,
    ) -> Option<Self::Output> {
        OneOrManyVisitor
            .visit_array(ctx, items, range, name)
            .map(|events| WorkflowTriggers(events.0))
    }

    fn visit_map(
        self,
        ctx: &mut dyn DeserializationContext<State = S>,
        members: &mut MapMembers<'_, S>,
        _range: TextRange,
        _name: &str,
    ) -> Option<Self::Output> {
        let events = members
            .flatten()
            .filter_map(|(key, _)| Text::deserialize(ctx, &key, ""))
            .map(|key| key.text().to_string())
            .collect();
        Some(WorkflowTriggers(events))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use biome_deserialize::yaml::deserialize_from_yaml_str;
    use biome_yaml_parser::parse_yaml;

    #[test]
    fn detects_workflow_paths() {
        for path in [
            ".github/workflows/ci.yml",
            "repo/.github/workflows/ci.yaml",
            "/abs/.github/workflows/release.yml",
        ] {
            assert!(is_github_workflow(Utf8Path::new(path)), "{path}");
        }
        for path in [
            "ci.yml",
            ".github/ci.yml",
            ".github/workflows/ci.json",
            ".github/workflows/nested/ci.yml",
            "github/workflows/ci.yml",
            ".github/actions/setup/action.yml",
        ] {
            assert!(!is_github_workflow(Utf8Path::new(path)), "{path}");
        }
    }

    #[test]
    fn detects_action_paths() {
        for path in [
            "action.yml",
            "action.yaml",
            ".github/actions/setup/action.yml",
            "/abs/repo/action.yaml",
        ] {
            assert!(is_github_action(Utf8Path::new(path)), "{path}");
        }
        for path in [
            "actions.yml",
            "action.json",
            "my-action.yml",
            ".github/workflows/action",
            ".github/workflows/ci.yml",
        ] {
            assert!(!is_github_action(Utf8Path::new(path)), "{path}");
        }
    }

    fn parse(source: &str) -> Workflow {
        let root = parse_yaml(source).tree();
        Workflow::from_root(&root).expect("The workflow should be deserialized")
    }

    #[test]
    fn deserializes_workflow() {
        let workflow = parse(
            r#"
name: CI
run-name: Run by ${{ github.actor }}
on:
  push:
    branches: [main]
  pull_request:
env:
  CI: True
  RETRIES: 3
  EMPTY:
jobs:
  build:
    name: Build
    runs-on: ubuntu-latest
    needs: [lint, test]
    if: github.ref == 'refs/heads/main'
    steps:
      - uses: actions/checkout@v4
      - id: setup
        name: Setup
        uses: actions/setup-node@v4
        with:
          node-version: 20
          cache: pnpm
      - run: pnpm test
        shell: bash
        working-directory: ./app
        env:
          FOO: bar
  deploy:
    uses: ./.github/workflows/deploy.yml
    with:
      dry-run: false
    unknown-key: ignored
"#,
        );

        let WorkflowName::Named { text, range } = workflow.name else {
            panic!("The name should be a string");
        };
        assert_eq!(text, "CI");
        assert_eq!(range, TextRange::new(7.into(), 9.into()));
        assert_eq!(
            workflow.run_name.as_deref(),
            Some("Run by ${{ github.actor }}")
        );
        assert_eq!(
            workflow.on,
            Some(WorkflowTriggers(vec![
                "push".to_string(),
                "pull_request".to_string()
            ]))
        );
        let env = workflow.env.unwrap();
        assert_eq!(env["CI"], Scalar::Bool(true));
        assert_eq!(env["RETRIES"], Scalar::Number(3.0));
        assert_eq!(env["EMPTY"], Scalar::Null);

        let jobs = workflow.jobs.unwrap();
        let build = jobs.get("build").unwrap();
        assert!(matches!(&build.name, WorkflowName::Named { text, .. } if text == "Build"));
        assert_eq!(
            build.runs_on,
            Some(RunsOn {
                group: None,
                labels: vec!["ubuntu-latest".to_string()]
            })
        );
        assert_eq!(
            build.needs,
            Some(OneOrMany(vec!["lint".to_string(), "test".to_string()]))
        );
        assert_eq!(
            build.r#if,
            Some(Condition::Expression(
                "github.ref == 'refs/heads/main'".to_string()
            ))
        );

        let steps: Vec<_> = build
            .steps
            .as_ref()
            .unwrap()
            .0
            .iter()
            .map(|entry| &entry.step)
            .collect();
        assert_eq!(steps.len(), 3);
        assert_eq!(
            steps[0].uses.as_ref().map(|uses| uses.text.as_str()),
            Some("actions/checkout@v4")
        );
        assert_eq!(steps[1].id.as_deref(), Some("setup"));
        let with = steps[1].with.as_ref().unwrap();
        assert_eq!(with["node-version"], Scalar::Number(20.0));
        assert_eq!(with["cache"], Scalar::String("pnpm".to_string()));
        assert_eq!(steps[2].run.as_deref(), Some("pnpm test"));
        assert_eq!(steps[2].shell.as_deref(), Some("bash"));
        assert_eq!(steps[2].working_directory.as_deref(), Some("./app"));
        assert_eq!(
            steps[2].env.as_ref().unwrap()["FOO"],
            Scalar::String("bar".to_string())
        );

        let deploy = jobs.get("deploy").unwrap();
        assert_eq!(
            deploy.uses.as_ref().map(|uses| uses.text.as_str()),
            Some("./.github/workflows/deploy.yml")
        );
        assert_eq!(
            deploy.with.as_ref().unwrap()["dry-run"],
            Scalar::Bool(false)
        );
    }

    #[test]
    fn deserializes_union_forms() {
        let workflow = parse(
            r#"
on: push
jobs:
  a:
    runs-on: [self-hosted, linux]
    needs: build
  b:
    runs-on:
      group: large
      labels: ubuntu-22.04
"#,
        );
        assert_eq!(
            workflow.on,
            Some(WorkflowTriggers(vec!["push".to_string()]))
        );
        let jobs = workflow.jobs.unwrap();
        assert_eq!(
            jobs.get("a").unwrap().runs_on.as_ref().unwrap().labels,
            ["self-hosted", "linux"]
        );
        assert_eq!(
            jobs.get("a").unwrap().needs,
            Some(OneOrMany(vec!["build".to_string()]))
        );
        assert_eq!(
            jobs.get("b").unwrap().runs_on,
            Some(RunsOn {
                group: Some("large".to_string()),
                labels: vec!["ubuntu-22.04".to_string()]
            })
        );

        let workflow = parse("on: [push, pull_request]");
        assert_eq!(
            workflow.on,
            Some(WorkflowTriggers(vec![
                "push".to_string(),
                "pull_request".to_string()
            ]))
        );
    }

    #[test]
    fn keeps_the_range_of_a_name_that_is_not_a_string() {
        for (source, expected) in [
            ("name:\n", "name:"),
            ("name: null\n", "null"),
            ("name: 123\n", "123"),
            ("name: true\n", "true"),
        ] {
            let WorkflowName::NotString(range) = parse(source).name else {
                panic!("{source}");
            };
            assert_eq!(expected, &source[range], "{source}");
        }
        assert!(matches!(parse("on: push\n").name, WorkflowName::Missing));
    }

    #[test]
    fn reports_incorrect_types() {
        let diagnostics =
            deserialize_from_yaml_str::<Workflow>("jobs:\n  a:\n    steps: build\n", "ci.yml")
                .into_diagnostics();
        assert!(!diagnostics.is_empty());

        let workflow = parse("jobs:\n  a:\n    steps: build\n");
        assert!(workflow.jobs.unwrap().get("a").unwrap().steps.is_none());
    }
}
