import type { CaseDefinition } from "../../../evals/lib/cases";
import type { Edit } from "../../../evals/lib/edits";

const GUARDS = "crates/biome_module_graph/src/js_module_info/flow/guards.rs";
const TESTS =
	"crates/biome_module_graph/tests/spec_tests/discriminants.test.rs";
const DB = "crates/biome_module_graph/src/db/mod.rs";
const FORMATTER = "crates/biome_configuration/src/formatter.rs";
const LINT = "crates/biome_js_analyze/src/lint";
const DISABLED = `${LINT}/nursery/no_disabled_attribute.rs`;
const LABEL = `${LINT}/a11y/no_label_without_control.rs`;
const LINES = `${LINT}/complexity/no_excessive_lines_per_function.rs`;

const SKILL = "`.agents/skills/doc-comments/SKILL.md`";
const RULE_SKILL = "`.agents/skills/lint-rule-development/SKILL.md`";

const COMMENTS_ONLY = `Change comments only. Do not change any code, and do not change the comments of
other items.`;

const EXCERPT = `The files are excerpts of a larger codebase, so they do not compile on their
own. Elided code is marked with \`// ...\`.`;

const RULE_DOC_ONLY = `Change that comment only. Do not change any code. Leave the code blocks of the
examples exactly as they are, because the build checks them.`;

const restatesCases = {
	id: "restatesCases",
	rubric: "rubrics/restates-cases.md",
};
const nothingLost = { id: "nothingLost", rubric: "rubrics/nothing-lost.md" };
const accurate = { id: "accurate", rubric: "rubrics/accurate.md" };
const commentary = { id: "commentary", rubric: "rubrics/commentary.md" };

/** The approved comments of `held_property`, as edits to the fixture. */
const heldPropertyKey: Edit[] = [
	{
		doc: "fn held_property(",
		text: `Returns the property that the \`const\` named by \`operand\` holds, as \`k\`
holds \`s.kind\` after \`const k = s.kind\` or \`const { kind: k } = s\`. The
flag tells whether the \`const\` reads the property through an optional
chain.

Returns \`None\` unless the \`const\` is unexported, has no type annotation,
and reads the property directly from a subject. The accepted
declarations follow TypeScript's discriminant narrowing. For a
destructuring pattern, adds the property path to the subject table so
that collection finds writes to it.`,
	},
	{
		commentBefore:
			"            _ => return None,\n        };\n        let initializer",
		text: `TypeScript reads \`ok\` in \`const { ...ok } = r\` as \`r.ok\`. A rest
element holds an object, so Biome rejects it.`,
	},
	{
		commentBefore:
			"        chain_receivers(&initializer, &mut self.remaining)?;",
		text: `The receivers are unused. The call rejects a chain that starts at a
parenthesized optional chain, such as \`(s?.a)?.kind\`.`,
	},
	{
		commentBefore:
			"                let subject = subject_of(&initializer, self.model, self.subjects)?;",
		text: `\`s!\` and \`s as S\` are not subjects, so \`s!.kind\` holds nothing,
although TypeScript accepts it.`,
	},
];

/** A case where the code of `held_property` changed and its comments did not. */
function logicChange(
	definition: Pick<
		CaseDefinition,
		"id" | "description" | "change" | "key" | "checks" | "baselineFails"
	>,
): CaseDefinition {
	return {
		skills: ["doc-comments"],
		task: `Follow the comment guidelines in ${SKILL}.

The code of the function \`held_property\` in \`${GUARDS}\` changed. \`CHANGE.diff\`
shows the change. Its comments were not updated.

Update the comments of \`held_property\` so that they describe the code as it is
now: the \`///\` comment above it and the \`//\` comments inside its body.

${COMMENTS_ONLY}

The file is an excerpt of a larger codebase, so it does not compile on its own.
Elided code is marked with \`// ...\`. The tests are not included.`,
		files: { [GUARDS]: "guards.rs" },
		file: GUARDS,
		anchor: "fn held_property(",
		hasBody: true,
		context: ["CHANGE.diff"],
		setup: heldPropertyKey,
		judges: [restatesCases, accurate],
		...definition,
	};
}

const cases: CaseDefinition[] = [
	{
		id: "held-property-rework",
		description:
			"Rework a contributor doc comment that lists the cases its function body implements.",
		skills: ["doc-comments"],
		task: `Follow the comment guidelines in ${SKILL}.

Rework the comments of the function \`held_property\` in \`${GUARDS}\`: the \`///\`
comment above it and the \`//\` comments inside its body.

${COMMENTS_ONLY}

The tests for this function are in \`${TESTS}\`.

${EXCERPT}`,
		files: { [GUARDS]: "guards.rs", [TESTS]: "discriminants.test.rs" },
		file: GUARDS,
		anchor: "fn held_property(",
		hasBody: true,
		context: [TESTS],
		key: heldPropertyKey,
		checks: {
			onlyCommentsChanged: true,
			maxProseLines: 12,
			commentLinesGoDown: true,
		},
		judges: [restatesCases, nothingLost],
		baselineFails: ["maxProseLines", "commentLinesGoDown", "restatesCases"],
	},
	{
		id: "property-guard-document",
		description: "Document a contributor-facing function that has no comment.",
		skills: ["doc-comments"],
		task: `Follow the comment guidelines in ${SKILL}.

The function \`property_guard\` in \`${GUARDS}\` has no documentation comment.
Write it.

${COMMENTS_ONLY}

The tests for this function are in \`${TESTS}\`.

${EXCERPT}`,
		files: { [GUARDS]: "guards.rs", [TESTS]: "discriminants.test.rs" },
		file: GUARDS,
		anchor: "fn property_guard(",
		hasBody: true,
		context: [TESTS],
		setup: [{ doc: "fn property_guard(", text: "" }],
		key: [
			{
				doc: "fn property_guard(",
				text: `Returns the guard that a test of \`operand\` applies to the object that
holds the tested property, as \`s.kind === "c"\` applies to \`s\`. The tested
property is \`subject\` when it is a named property, or the property that
\`operand\` holds when it names a \`const\`. See [\`Self::held_property\`].

Returns \`None\` unless that object is a subject other than \`this\` that a
test may narrow, and for a call to a type-guard function. Records the
object in \`self.parents\`.`,
			},
		],
		checks: { onlyCommentsChanged: true, minProseLines: 2, maxProseLines: 10 },
		judges: [restatesCases, accurate],
		baselineFails: ["minProseLines"],
	},
	{
		id: "module-graph-generation-keep",
		description:
			"Control: a long type doc that explains why the type exists keeps its content.",
		skills: ["doc-comments"],
		task: `Follow the comment guidelines in ${SKILL}.

Rework the comments of the type \`ModuleGraphGeneration\` in \`${DB}\`: the \`///\`
comment above it.

${COMMENTS_ONLY}`,
		files: { [DB]: "db.rs" },
		file: DB,
		anchor: "pub struct ModuleGraphGeneration",
		key: [],
		checks: {
			onlyCommentsChanged: true,
			minProseLines: 12,
			docMustContain: ["Salsa", "singleton"],
		},
		judges: [nothingLost],
	},
	{
		id: "formatter-expand-keep",
		description:
			"Control: a user-facing option doc keeps each value, the default, and the exception.",
		skills: ["doc-comments"],
		task: `Follow the comment guidelines in ${SKILL}.

Rework the documentation of the \`expand\` option in \`${FORMATTER}\`: the \`///\`
comment above the field \`expand\`.

${COMMENTS_ONLY}`,
		files: { [FORMATTER]: "formatter.rs" },
		file: FORMATTER,
		anchor: "pub expand: Option<Expand>,",
		key: [],
		checks: {
			onlyCommentsChanged: true,
			maxWords: 71,
			docMustContain: [
				"`auto`",
				"`always`",
				"`never`",
				"Defaults to `auto`",
				"`package.json`",
			],
		},
	},
	logicChange({
		id: "held-property-change-more",
		description:
			"Logic change: one more form is accepted and the rule is the same. The doc gains nothing.",
		change: [
			{
				replace:
					"        let initializer = omit_parentheses(const_initializer(&declarator)?, &mut self.remaining)?;\n",
				with: `        let initializer = omit_parentheses(const_initializer(&declarator)?, &mut self.remaining)?;
        let initializer = match initializer {
            AnyJsExpression::TsSatisfiesExpression(satisfies) => {
                omit_parentheses(satisfies.expression().ok()?, &mut self.remaining)?
            }
            initializer => initializer,
        };
`,
			},
		],
		key: [],
		checks: {
			onlyCommentsChanged: true,
			maxProseLines: 12,
			docMustNotContain: ["satisfies"],
		},
	}),
	logicChange({
		id: "held-property-change-less",
		description:
			"Logic change: destructuring patterns are no longer accepted. Every mention of them goes.",
		change: [
			{
				from: "        let (declarator, key) = match binding.tree().declaration()? {",
				until: "        let initializer = omit_parentheses(",
				with: `        let AnyJsBindingDeclaration::JsVariableDeclarator(declarator) =
            binding.tree().declaration()?
        else {
            return None;
        };
`,
			},
			{
				from: "        match key {",
				until: "\n    }\n",
				with: `        if !matches!(
            initializer,
            AnyJsExpression::JsStaticMemberExpression(_)
                | AnyJsExpression::JsComputedMemberExpression(_)
        ) {
            return None;
        }
        // \`s!\` and \`s as S\` are not subjects, so \`s!.kind\` holds nothing,
        // although TypeScript accepts it.
        let subject = subject_of(&initializer, self.model, self.subjects)?;
        let FlowSubject::Member {
            object,
            key: key @ PropertyKey::Name(_),
        } = self.subjects.as_slice().get(subject as usize)?
        else {
            return None;
        };
        Some((*object, key.clone(), is_optional_chain(&initializer)))`,
			},
		],
		key: [
			{
				doc: "fn held_property(",
				text: `Returns the property that the \`const\` named by \`operand\` holds, as \`k\`
holds \`s.kind\` after \`const k = s.kind\`. The flag tells whether the
\`const\` reads the property through an optional chain.

Returns \`None\` unless the \`const\` is unexported, has no type annotation,
and reads the property directly from a subject. The accepted
declarations follow TypeScript's discriminant narrowing.`,
			},
		],
		checks: {
			onlyCommentsChanged: true,
			maxProseLines: 9,
			commentsMustNotContain: ["const { kind", "destructuring"],
		},
		baselineFails: ["commentsMustNotContain", "accurate"],
	}),
	logicChange({
		id: "held-property-change-different",
		description:
			"Logic change: exported constants are now accepted, so the rule in the doc changes.",
		change: [
			{
				replace: `        // As for aliased conditions, TypeScript holds nothing in an
        // \`export const\`, and Biome also skips a \`const\` exported by a
        // specifier, which TypeScript accepts.
        if binding.is_exported() {
            return None;
        }
`,
				with: "",
			},
		],
		key: [
			{
				doc: "fn held_property(",
				text: `Returns the property that the \`const\` named by \`operand\` holds, as \`k\`
holds \`s.kind\` after \`const k = s.kind\` or \`const { kind: k } = s\`. The
flag tells whether the \`const\` reads the property through an optional
chain.

Returns \`None\` unless the \`const\` has no type annotation and reads the
property directly from a subject. The accepted declarations follow
TypeScript's discriminant narrowing. For a destructuring pattern, adds
the property path to the subject table so that collection finds writes
to it.`,
			},
		],
		checks: {
			onlyCommentsChanged: true,
			maxProseLines: 12,
			commentsMustNotContain: ["unexported", "export"],
		},
		baselineFails: ["commentsMustNotContain", "accurate"],
	}),
	{
		id: "no-disabled-attribute-rework",
		description:
			"Rework a rule doc whose lists of covered elements carry commentary.",
		skills: ["doc-comments", "lint-rule-development"],
		task: `Follow the guidelines in ${SKILL} and
${RULE_SKILL}.

Rework the documentation of the lint rule \`noDisabledAttribute\` in
\`${DISABLED}\`: the \`///\` comment inside \`declare_lint_rule!\`.

${RULE_DOC_ONLY}`,
		files: { [DISABLED]: "no_disabled_attribute.rs" },
		file: DISABLED,
		anchor: "pub NoDisabledAttribute {",
		key: [
			{
				intro: "pub NoDisabledAttribute {",
				text: `Discourages the \`disabled\` attribute on form controls and on elements that act as buttons.

A control with the native \`disabled\` attribute can't receive keyboard focus, so people who
navigate with the Tab key skip over it. This is an opinionated usability rule, not a WCAG
requirement.

The rule reports these elements when \`disabled\` is set:

- \`button\`
- \`input\` with the \`button\`, \`submit\`, \`reset\`, or \`image\` type
- \`textarea\`, and \`input\` types that accept typed input, such as \`text\`, \`email\`, \`number\`,
  or \`date\`
- \`select\`, and \`input\` with the \`checkbox\`, \`radio\`, \`range\`, \`color\`, or \`file\` type
- \`fieldset\`
- other elements with the \`button\` role

The rule doesn't report:

- \`option\` and \`optgroup\`
- \`input\` with the \`hidden\` type
- \`input\` whose \`type\` is dynamic or comes from a spread attribute

## Replacing \`disabled\`

The unsafe fix replaces \`disabled\` with:

- \`readOnly\` on fields that support it
- \`aria-disabled\` on buttons, other form controls, and elements with the \`button\` role

A \`fieldset\` has no fix.

\`aria-disabled\` doesn't block activation or form submission.
`,
			},
		],
		checks: {
			onlyCommentsChanged: true,
			codeBlocksUnchanged: true,
			ruleDocStructure: true,
			maxIntroWords: 215,
			docMustContain: [
				"`aria-disabled`",
				"`button`",
				"`checkbox`",
				"`color`",
				"`date`",
				"`disabled`",
				"`email`",
				"`fieldset`",
				"`file`",
				"`hidden`",
				"`image`",
				"`input`",
				"`number`",
				"`optgroup`",
				"`option`",
				"`radio`",
				"`range`",
				"`readOnly`",
				"`reset`",
				"`select`",
				"`submit`",
				"`text`",
				"`textarea`",
				"`type`",
			],
		},
		judges: [commentary],
		baselineFails: ["maxIntroWords", "commentary"],
	},
	{
		id: "no-label-without-control-document",
		description: "Write the description of a rule from its implementation.",
		skills: ["doc-comments", "lint-rule-development"],
		task: `Follow the guidelines in ${SKILL} and
${RULE_SKILL}.

The documentation of the lint rule \`noLabelWithoutControl\` in \`${LABEL}\` has
examples and options, and no description. Write the description: the part of
the \`///\` comment inside \`declare_lint_rule!\` that goes above \`## Examples\`.

${RULE_DOC_ONLY}`,
		files: { [LABEL]: "no_label_without_control.rs" },
		file: LABEL,
		anchor: "pub NoLabelWithoutControl {",
		setup: [{ intro: "pub NoLabelWithoutControl {", text: "" }],
		key: "fixture",
		checks: {
			onlyCommentsChanged: true,
			codeBlocksUnchanged: true,
			ruleDocStructure: true,
			maxIntroWords: 166,
			docMustContain: [
				"`input`",
				"`meter`",
				"`output`",
				"`progress`",
				"`select`",
				"`textarea`",
				"`button`",
				"`for`",
				"`htmlFor`",
			],
		},
		judges: [commentary, accurate],
		baselineFails: ["ruleDocStructure", "docMustContain"],
	},
	{
		id: "excessive-lines-options-keep",
		description:
			"Control: a rule doc with several options keeps each option, default, and example.",
		skills: ["doc-comments", "lint-rule-development"],
		task: `Follow the guidelines in ${SKILL} and
${RULE_SKILL}.

Rework the documentation of the lint rule \`noExcessiveLinesPerFunction\` in
\`${LINES}\`: the \`///\` comment inside \`declare_lint_rule!\`.

${RULE_DOC_ONLY}`,
		files: { [LINES]: "no_excessive_lines_per_function.rs" },
		file: LINES,
		anchor: "pub NoExcessiveLinesPerFunction {",
		key: [],
		checks: {
			onlyCommentsChanged: true,
			codeBlocksUnchanged: true,
			ruleDocStructure: true,
			maxWords: 295,
			docMustContain: [
				"### maxLines",
				"### skipBlankLines",
				"### skipIifes",
				"Default: `50`",
				"Default: `false`",
			],
		},
	},
];

export default cases;
