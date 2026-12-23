//! Here, we put test cases where lint rules are enabled via package.json dependencies

use crate::TestArgs as Args;
use crate::run_cli_with_dyn_fs;
use crate::snap_test::{SnapshotPayload, assert_cli_snapshot};
use biome_console::BufferConsole;
use biome_fs::TemporaryFs;

#[test]
fn enables_react_rules_via_dependencies() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("enables_react_rules_via_dependencies");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "react": "^16.0.0"
    }
}
"#,
    );

    let content = r#"
import { useCallback } from "react";

function Component2() {
    const [local,SetLocal] = useState(0);
    const handle = useCallback(() => {
      console.log(local);
    }, [local, local]);
}
    "#;
    fs.create_file("test.jsx", content);

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_react_rules_via_dependencies",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn enables_react_rules_via_dependencies_inside_scanner_ignored_ancestor() {
    let mut console = BufferConsole::default();
    let mut fs =
        TemporaryFs::new("enables_react_rules_via_dependencies_inside_scanner_ignored_ancestor");
    fs.create_file(
        ".cache/project/package.json",
        r#"{
    "dependencies": {
        "react": "19.2.0"
    }
}
"#,
    );
    fs.create_file(
        ".cache/project/biome.json",
        r#"{
    "linter": {
        "rules": {
            "preset": "recommended"
        }
    }
}
"#,
    );
    fs.create_file(
        ".cache/project/src/state.jsx",
        r#"import { useEffect, useState } from "react";

export function Counter() {
    const [count] = useState(0);
    useEffect(() => {
        document.title = "Counter";
    }, [count]);
    return <p>{count}</p>;
}
"#,
    );
    fs.append_to_working_directory(".cache/project");

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_react_rules_via_dependencies_inside_scanner_ignored_ancestor",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn enables_test_globals_via_dependencies() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("enables_test_globals_via_dependencies");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "mocha": "10.0.0"
    }
}
"#,
    );

    let content = r#"
describe("foo", () => {
	beforeEach(() => {
	});
	beforeEach(() => {
	});
	test("bar", () => {
		someFn();
	});
});
    "#;
    fs.create_file("test.js", content);

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_test_globals_via_dependencies",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn mocha_globals_are_not_flagged_as_undeclared() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("mocha_globals_are_not_flagged_as_undeclared");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "mocha": "10.0.0"
    }
}
"#,
    );

    // Exercise globals from the BDD interface (describe, it, before/after hooks,
    // aliases and pending variants) and the TDD interface (suite, test, setup/teardown
    // hooks) so that none of them are reported as undeclared variables.
    let content = r#"
// BDD interface
describe("bdd suite", () => {
    context("a context block", () => {
        before(() => {});
        after(() => {});
        beforeEach(() => {});
        afterEach(() => {});

        it("passes", () => {});
        specify("also passes", () => {});

        xit("is pending", () => {});
        xspecify("also pending", () => {});
    });

    xdescribe("pending suite", () => {});
    xcontext("pending context", () => {});
});

// TDD interface
suite("tdd suite", () => {
    suiteSetup(() => {});
    suiteTeardown(() => {});
    setup(() => {});
    teardown(() => {});

    test("passes", () => {});
});
    "#;
    fs.create_file("test.js", content);

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "mocha_globals_are_not_flagged_as_undeclared",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn enables_rules_via_dependencies_but_disable_rule_from_config() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("enables_rules_via_dependencies_but_disable_rule_from_config");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "react": "latest"
    }
}
"#,
    );

    let content = r#"
import { useCallback } from "react";

function Component2() {
    const [local,SetLocal] = useState(0);
    const handle = useCallback(() => {
      console.log(local);
    }, [local, local]);
}
    "#;
    fs.create_file("test.jsx", content);

    fs.create_file(
        "biome.json",
        r#"{
    "linter": {
        "rules": {
            "correctness": {
                "useExhaustiveDependencies": "off"
            }
        }
    }
}
"#,
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_rules_via_dependencies_but_disable_rule_from_config",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn enables_rules_via_dependencies_but_disable_domain_from_config() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("enables_rules_via_dependencies_but_disable_domain_from_config");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "react": "^18.0.0"
    }
}
"#,
    );

    let content = r#"
import { useEffect, useState } from "react";

function Component2() {
    const [local, setLocal] = useState(0);
    useEffect(() => {
      console.log(local);
    }, []);
}
    "#;
    fs.create_file("test.jsx", content);

    fs.create_file(
        "biome.json",
        r#"{
    "linter": {
        "domains": {
            "react": "none"
        }
    }
}
"#,
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_rules_via_dependencies_but_disable_domain_from_config",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn enables_rules_via_dependencies_when_setting_domains_in_config() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("enables_rules_via_dependencies_when_setting_domains_in_config");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "react": "^18.0.0"
    }
}
"#,
    );

    let content = r#"
import { useEffect, useState } from "react";

function Component2() {
    const [local, setLocal] = useState(0);
    useEffect(() => {
      console.log(local);
    }, []);
}
    "#;
    fs.create_file("test.jsx", content);

    fs.create_file(
        "biome.json",
        r#"{
    "linter": {
        "domains": {
            "test": "recommended"
        }
    }
}
"#,
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_err(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_rules_via_dependencies_when_setting_domains_in_config",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn enables_next_rules_via_dependencies() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("enables_next_rules_via_dependencies");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "next": ">=14.0.0"
    }
}"#,
    );

    fs.create_file(
        "test.jsx",
        r#"import React from 'react';

function IndexPage() {
    return (
        <div>
            <img alt="Foo" />
            <p>Some content</p>
        </div>
    );
}

export default IndexPage;
"#,
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "enables_next_rules_via_dependencies",
        fs.create_mem(),
        console,
        result,
    ));
}

#[test]
fn doesnt_enable_rules_when_recommended_is_false() {
    let mut console = BufferConsole::default();
    let mut fs = TemporaryFs::new("doesnt_enable_rules_when_recommended_is_false");
    fs.create_file(
        "package.json",
        r#"{
    "dependencies": {
        "react": "^16.0.0"
    }
}
"#,
    );

    let content = r#"
import { useCallback } from "react";

function Component2() {
    const [local,SetLocal] = useState(0);
    const handle = useCallback(() => {
      console.log(local);
    }, [local, local]);
}
    "#;
    fs.create_file("test.jsx", content);

    fs.create_file(
        "biome.json",
        r#"{
"linter": {
    "rules": {
        "recommended": false
    }
}
    }"#,
    );

    let result = run_cli_with_dyn_fs(
        Box::new(fs.create_os()),
        &mut console,
        Args::from(["lint", fs.cli_path()].as_slice()),
    );

    assert!(result.is_ok(), "run_cli returned {result:?}");

    assert_cli_snapshot(SnapshotPayload::new(
        module_path!(),
        "doesnt_enable_rules_when_recommended_is_false",
        fs.create_mem(),
        console,
        result,
    ));
}
