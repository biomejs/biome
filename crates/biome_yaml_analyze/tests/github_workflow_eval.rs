use biome_yaml_analyze::github_workflow::{is_github_workflow_path, validate_workflow};
use biome_yaml_parser::parse_yaml;
use camino::Utf8Path;
use std::fs;

#[test]
fn path_matching_requires_github_workflows_directory() {
    assert!(is_github_workflow_path(Utf8Path::new(
        ".github/workflows/ci.yml"
    )));
    assert!(is_github_workflow_path(Utf8Path::new(
        "/repo/.github/workflows/release.yaml"
    )));
    assert!(!is_github_workflow_path(Utf8Path::new(
        ".github/workflows/nested/ci.yml"
    )));
    assert!(!is_github_workflow_path(Utf8Path::new(
        ".github/actions/my-action/action.yml"
    )));
    assert!(!is_github_workflow_path(Utf8Path::new("examples/ci.yml")));
    assert!(!is_github_workflow_path(Utf8Path::new(
        ".github/workflows/actions.lock"
    )));
}

#[test]
fn validates_parallel_steps_and_step_id_scoping() {
    let yaml = r#"
on: push
jobs:
  ci:
    runs-on: ubuntu-latest
    steps:
      - id: prep
        run: echo "ok"
      - parallel:
          - id: fmt
            run: echo "${{ steps.prep.outputs.x }}"
          - id: clippy
            run: echo "${{ steps.fmt.outputs.y }}"
      - run: echo "${{ steps.fmt.outputs.y }}"
"#;
    let parsed = parse_yaml(yaml);
    let issues = validate_workflow(&parsed.tree());
    // `clippy` runs in parallel with `fmt`, so referencing `steps.fmt` inside `clippy` should be
    // flagged, while referencing `steps.fmt` AFTER the `parallel:` block must succeed.
    assert_eq!(
        issues.len(),
        1,
        "expected exactly 1 issue, got: {issues:#?}"
    );
    assert!(issues[0].message.contains("steps.fmt"));
}

/// Prints every finding for the workflows in the directories listed in `GHA_EVAL_DIRS`
/// (separated by `:`), one `EVAL<TAB>file<TAB>line<TAB>message` line each, and a line with
/// `0` for files without findings. Used to score the rule against external corpora.
#[test]
#[ignore = "evaluation harness for external workflow corpora"]
fn eval_corpus() {
    let Ok(dirs) = std::env::var("GHA_EVAL_DIRS") else {
        return;
    };
    for dir in dirs.split(':') {
        let mut files: Vec<_> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("yml" | "yaml")
                )
            })
            .collect();
        files.sort();
        for path in files {
            let content = fs::read_to_string(&path).unwrap();
            let name = path.file_stem().unwrap().to_string_lossy();
            let issues = validate_workflow(&parse_yaml(&content).tree());
            if issues.is_empty() {
                println!("EVAL\t{name}\t0\t");
            }
            for issue in issues {
                let offset = usize::from(issue.range.start()).min(content.len());
                let line = content[..offset].matches('\n').count() + 1;
                println!("EVAL\t{name}\t{line}\t{}", issue.message);
            }
        }
    }
}
