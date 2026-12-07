//! The template pass: reads the host document into scripts, template scopes,
//! the places where guest snippets are expected, and the names that the
//! markup itself refers to.
//!
//! This pass reads the HTML tree only. The JavaScript pass later attaches the
//! guest snippets to the places recorded here by their content range, which is
//! the range of the `HtmlTextExpression` literal that the workspace parsed.

use super::builder::{ModelBuilder, NewSymbol};
use super::model::*;
use biome_html_syntax::{
    AnyHtmlAttribute, AnyHtmlAttributeInitializer, AnyHtmlComponentObjectName, AnyHtmlTagName,
    AnySvelteAwaitClauses, AnySvelteBindingProperty, AnySvelteBlock, AnySvelteBlockItem,
    AnySvelteDirective, AnySvelteDirectiveInitializerClause, AnySvelteMemberObject,
    HtmlAttributeList, HtmlElement, HtmlElementList, HtmlRoot, HtmlSelfClosingElement,
    HtmlSingleTextExpression, HtmlSyntaxNode, HtmlSyntaxToken, HtmlTextExpression,
    SvelteDirectiveValue,
};
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList, TextRange, TextSize, TokenText};
use rustc_hash::FxHashMap;

/// The scopes that exist in every component.
#[derive(Clone, Copy)]
pub(crate) struct ComponentScopes {
    pub(crate) module: ScopeId,
    pub(crate) instance: ScopeId,
}

/// Where a template snippet is expected, recorded before the snippets are read.
#[derive(Clone, Copy)]
pub(crate) struct Expected {
    pub(crate) host: SnippetHost,
    /// The scope that resolves the snippet's free names and receives its
    /// declarations.
    pub(crate) scope: ScopeId,
    /// For a `{#snippet}` signature, the scope that receives the snippet's
    /// name rather than its parameters.
    pub(crate) name_scope: Option<ScopeId>,
}

/// A name that the markup refers to outside of any snippet.
pub(crate) struct MarkupRef {
    pub(crate) name: TokenText,
    pub(crate) range: TextRange,
    pub(crate) site: RefSite,
    pub(crate) access: Access,
    pub(crate) scope: ScopeId,
}

/// What the template pass leaves for the JavaScript pass.
pub(crate) struct Template {
    pub(crate) scopes: ComponentScopes,
    pub(crate) expected: FxHashMap<TextRange, Expected>,
    pub(crate) markup_refs: Vec<MarkupRef>,
    /// The value of `<svelte:options runes>`, when it is a literal.
    pub(crate) runes_option: Option<bool>,
}

pub(crate) fn collect_template(builder: &mut ModelBuilder, root: &HtmlRoot) -> Template {
    let module = builder.add_scope(ScopeKind::Module, None);
    let instance = builder.add_scope(ScopeKind::Instance, Some(module));
    let template = builder.add_scope(ScopeKind::Template, Some(instance));
    let mut visitor = TemplateVisitor {
        builder,
        template: Template {
            scopes: ComponentScopes { module, instance },
            expected: FxHashMap::default(),
            markup_refs: Vec::new(),
            runes_option: None,
        },
    };
    visitor.visit_children(root.items().syntax(), template, true);
    visitor.template
}

struct TemplateVisitor<'a> {
    builder: &'a mut ModelBuilder,
    template: Template,
}

impl TemplateVisitor<'_> {
    fn expect(&mut self, expression: &HtmlTextExpression, host: SnippetHost, scope: ScopeId) {
        if let Ok(token) = expression.html_literal_token() {
            self.expect_range(token.text_range(), host, scope, None);
        }
    }

    fn expect_range(
        &mut self,
        range: TextRange,
        host: SnippetHost,
        scope: ScopeId,
        name_scope: Option<ScopeId>,
    ) {
        self.template.expected.insert(
            range,
            Expected {
                host,
                scope,
                name_scope,
            },
        );
    }

    /// Expects every template expression under `node` as a plain expression.
    ///
    /// This covers constructs that declare nothing, such as attribute values,
    /// and nodes the parser could not classify.
    fn expect_all(&mut self, node: &HtmlSyntaxNode, scope: ScopeId) {
        for descendant in node.descendants() {
            if let Some(expression) = HtmlTextExpression::cast(descendant) {
                self.expect(&expression, SnippetHost::Expression, scope);
            }
        }
    }

    fn reference(
        &mut self,
        token: &HtmlSyntaxToken,
        site: RefSite,
        access: Access,
        scope: ScopeId,
    ) {
        self.template.markup_refs.push(MarkupRef {
            name: token.token_text_trimmed(),
            range: token.text_trimmed_range(),
            site,
            access,
            scope,
        });
    }

    /// Visits the children of the list node `children`.
    fn visit_children(&mut self, children: &HtmlSyntaxNode, scope: ScopeId, is_root: bool) {
        for node in children.children() {
            let node = &node;
            if let Some(element) = HtmlElement::cast_ref(node) {
                self.visit_element(&element, scope, is_root);
            } else if let Some(element) = HtmlSelfClosingElement::cast_ref(node) {
                if let Ok(name) = element.name() {
                    if is_root && name.syntax().text_trimmed() == "svelte:options" {
                        self.read_options(&element.attributes());
                    }
                    self.visit_tag_name(&name, scope);
                }
                self.visit_attributes(&element.attributes(), scope);
            } else if let Some(block) = AnySvelteBlock::cast_ref(node) {
                self.visit_block(&block, scope, is_root);
            } else if let Some(expression) = HtmlSingleTextExpression::cast_ref(node) {
                if let Some(expression) = expression.expression() {
                    self.expect(&expression, SnippetHost::Expression, scope);
                }
            } else {
                self.expect_all(node, scope);
            }
        }
    }

    fn visit_element(&mut self, element: &HtmlElement, scope: ScopeId, is_root: bool) {
        let Ok(opening) = element.opening_element() else {
            self.expect_all(element.syntax(), scope);
            return;
        };
        let name = opening.name().ok();
        let tag = name
            .as_ref()
            .map_or_else(String::new, |name| name.syntax().text_trimmed().to_string());
        if is_root && element.is_script_tag() {
            let attributes = opening.attributes();
            let is_module = attributes.find_attribute_by_name("module").is_some()
                || has_static_value(&attributes, "context", "module");
            let (kind, scope) = if is_module {
                (ScriptKind::Module, self.template.scopes.module)
            } else {
                (ScriptKind::Instance, self.template.scopes.instance)
            };
            self.builder.add_script(kind, element.range(), scope);
            return;
        }
        if is_root && tag == "style" {
            return;
        }
        if is_root && tag == "svelte:options" {
            self.read_options(&opening.attributes());
        }
        if let Some(name) = &name {
            self.visit_tag_name(name, scope);
        }
        self.visit_attributes(&opening.attributes(), scope);
        let children = self.builder.add_scope(ScopeKind::Element, Some(scope));
        self.visit_children(element.children().syntax(), children, false);
    }

    /// Records the reference from a component tag to the binding that holds
    /// the component: `Button` for `<Button>`, `ui` for `<ui.Button>`.
    fn visit_tag_name(&mut self, name: &AnyHtmlTagName, scope: ScopeId) {
        if let Some(token) = component_token(name) {
            self.reference(&token, RefSite::TagName, Access::Read, scope);
        }
    }

    /// Reads `runes` from `<svelte:options>`: no value, a quoted value, or an
    /// expression whose text is a boolean literal.
    fn read_options(&mut self, attributes: &HtmlAttributeList) {
        let Some(AnyHtmlAttribute::HtmlAttribute(attribute)) =
            attributes.find_attribute_by_name("runes")
        else {
            return;
        };
        let Some(initializer) = attribute.initializer() else {
            self.template.runes_option = Some(true);
            return;
        };
        let text = match initializer.value() {
            Ok(AnyHtmlAttributeInitializer::HtmlString(string)) => string
                .inner_string_text()
                .ok()
                .map(|text| text.text().to_string()),
            Ok(AnyHtmlAttributeInitializer::HtmlAttributeSingleTextExpression(expression)) => {
                expression
                    .expression()
                    .ok()
                    .and_then(|expression| expression.html_literal_token().ok())
                    .map(|token| token.text_trimmed().to_string())
            }
            _ => None,
        };
        // The literal token of `runes={ true }` keeps the spaces inside the braces.
        self.template.runes_option = match text.as_deref().map(str::trim) {
            Some("true") => Some(true),
            Some("false") => Some(false),
            _ => None,
        };
    }

    fn visit_attributes(&mut self, attributes: &HtmlAttributeList, scope: ScopeId) {
        for attribute in attributes.iter() {
            let AnyHtmlAttribute::AnySvelteDirective(directive) = &attribute else {
                self.expect_all(attribute.syntax(), scope);
                continue;
            };
            let Some((kind, value)) = directive_parts(directive) else {
                self.expect_all(attribute.syntax(), scope);
                continue;
            };
            let property = value.property().ok();
            if matches!(kind, DirectiveKind::NamesFunction)
                && let Some(token) = property.as_ref().and_then(property_root_token)
            {
                self.reference(&token, RefSite::Directive, Access::Call, scope);
            }
            match value.initializer() {
                None => {
                    // A directive without a value refers to the name it binds:
                    // `bind:value` reads and writes `value`, and `class:active`
                    // reads `active`.
                    let access = match kind {
                        DirectiveKind::Bind => Access::Mutate,
                        DirectiveKind::ReadsName => Access::Read,
                        DirectiveKind::NamesFunction => continue,
                    };
                    if let Some(token) = property.as_ref().and_then(property_name_token) {
                        self.reference(&token, RefSite::Directive, access, scope);
                    }
                }
                Some(AnySvelteDirectiveInitializerClause::HtmlAttributeInitializerClause(
                    initializer,
                )) => {
                    let host = if kind == DirectiveKind::Bind {
                        SnippetHost::BindTarget
                    } else {
                        SnippetHost::Expression
                    };
                    for descendant in initializer.syntax().descendants() {
                        if let Some(expression) = HtmlTextExpression::cast(descendant) {
                            self.expect(&expression, host, scope);
                        }
                    }
                }
                Some(
                    AnySvelteDirectiveInitializerClause::SvelteBindFunctionBindingInitializerClause(
                        initializer,
                    ),
                ) => self.expect_all(initializer.syntax(), scope),
            }
        }
    }

    fn branch(&mut self, kind: ScopeKind, children: &HtmlElementList, scope: ScopeId) -> ScopeId {
        let branch = self.builder.add_scope(kind, Some(scope));
        self.visit_children(children.syntax(), branch, false);
        branch
    }

    fn visit_block(&mut self, block: &AnySvelteBlock, scope: ScopeId, is_root: bool) {
        match block {
            AnySvelteBlock::SvelteIfBlock(if_block) => {
                if let Ok(opening) = if_block.opening_block() {
                    if let Ok(expression) = opening.expression() {
                        self.expect(&expression, SnippetHost::Expression, scope);
                    }
                    self.branch(ScopeKind::Branch, &opening.children(), scope);
                }
                for clause in if_block.else_if_clauses() {
                    if let Ok(expression) = clause.expression() {
                        self.expect(&expression, SnippetHost::Expression, scope);
                    }
                    self.branch(ScopeKind::Branch, &clause.children(), scope);
                }
                if let Some(clause) = if_block.else_clause() {
                    self.branch(ScopeKind::Branch, &clause.children(), scope);
                }
            }
            AnySvelteBlock::SvelteEachBlock(each_block) => {
                let body = self.builder.add_scope(ScopeKind::Each, Some(scope));
                if let Ok(opening) = each_block.opening_block() {
                    // The iterable is evaluated outside the names of the block.
                    if let Ok(list) = opening.list() {
                        self.expect(&list, SnippetHost::Expression, scope);
                    }
                    match opening.item() {
                        Some(AnySvelteBlockItem::SvelteEachBindingClause(binding)) => {
                            if let Ok(clause) = binding.clause() {
                                self.expect(&clause, SnippetHost::EachBinding, body);
                            }
                        }
                        Some(AnySvelteBlockItem::SvelteEachKeyedItem(item)) => {
                            if let Some(token) = item
                                .index()
                                .and_then(|index| index.value().ok())
                                .and_then(|name| name.ident_token().ok())
                            {
                                self.declare_markup_name(&token, SymbolKind::EachIndex, body);
                            }
                        }
                        None => {}
                    }
                }
                self.visit_children(each_block.children().syntax(), body, false);
                if let Some(clause) = each_block.else_clause() {
                    self.branch(ScopeKind::Branch, &clause.children(), scope);
                }
            }
            AnySvelteBlock::SvelteAwaitBlock(await_block) => {
                if let Ok(opening) = await_block.opening_block() {
                    if let Ok(expression) = opening.expression() {
                        self.expect(&expression, SnippetHost::Expression, scope);
                    }
                    // `{#await promise then value}` renders its children once
                    // the promise resolves, `{#await promise catch error}`
                    // once it rejects, and `{#await promise}` while it is
                    // pending.
                    let (name, kind) = if let Some(clause) = opening.then_clause() {
                        (clause.name(), SymbolKind::AwaitValue)
                    } else if let Some(clause) = opening.catch_clause() {
                        (clause.name(), SymbolKind::AwaitError)
                    } else {
                        (None, SymbolKind::AwaitValue)
                    };
                    let branch = self.builder.add_scope(ScopeKind::Branch, Some(scope));
                    if let Some(name) = name {
                        self.declare_await_name(&name, kind, branch);
                    }
                    self.visit_children(opening.children().syntax(), branch, false);
                }
                for clause in await_block.clauses() {
                    let (name, kind, children) = match clause {
                        AnySvelteAwaitClauses::SvelteAwaitThenBlock(then) => {
                            (then.name(), SymbolKind::AwaitValue, then.children())
                        }
                        AnySvelteAwaitClauses::SvelteAwaitCatchBlock(catch) => {
                            (catch.name(), SymbolKind::AwaitError, catch.children())
                        }
                        AnySvelteAwaitClauses::SvelteBogusBlock(bogus) => {
                            self.expect_all(bogus.syntax(), scope);
                            continue;
                        }
                    };
                    let branch = self.builder.add_scope(ScopeKind::Branch, Some(scope));
                    if let Some(name) = name {
                        self.declare_await_name(&name, kind, branch);
                    }
                    self.visit_children(children.syntax(), branch, false);
                }
            }
            AnySvelteBlock::SvelteKeyBlock(key_block) => {
                if let Some(expression) = key_block
                    .opening_block()
                    .ok()
                    .and_then(|opening| opening.expression().ok())
                {
                    self.expect(&expression, SnippetHost::Expression, scope);
                }
                self.branch(ScopeKind::Branch, &key_block.children(), scope);
            }
            AnySvelteBlock::SvelteSnippetBlock(snippet_block) => {
                let Ok(opening) = snippet_block.opening_block() else {
                    self.expect_all(snippet_block.syntax(), scope);
                    return;
                };
                let body = self.builder.add_scope(ScopeKind::Snippet, Some(scope));
                // A snippet at the top level of the template is also visible
                // to both scripts.
                let name_scope = if is_root {
                    self.template.scopes.module
                } else {
                    scope
                };
                if let Ok(token) = opening
                    .expression()
                    .and_then(|expression| expression.html_literal_token())
                {
                    self.expect_range(
                        token.text_range(),
                        SnippetHost::SnippetSignature,
                        body,
                        Some(name_scope),
                    );
                }
                self.visit_children(opening.children().syntax(), body, false);
            }
            AnySvelteBlock::SvelteConstBlock(tag) => {
                if let Ok(expression) = tag.expression() {
                    self.expect(&expression, SnippetHost::Declaration, scope);
                }
            }
            AnySvelteBlock::SvelteDeclarationBlock(tag) => {
                if let Ok(declaration) = tag.declaration() {
                    self.expect(&declaration, SnippetHost::Declaration, scope);
                }
            }
            AnySvelteBlock::SvelteRenderBlock(tag) => {
                if let Ok(expression) = tag.expression() {
                    self.expect(&expression, SnippetHost::Expression, scope);
                }
            }
            AnySvelteBlock::SvelteHtmlBlock(tag) => {
                if let Ok(expression) = tag.expression() {
                    self.expect(&expression, SnippetHost::Expression, scope);
                }
            }
            AnySvelteBlock::SvelteDebugBlock(tag) => {
                for name in tag.bindings().iter().flatten() {
                    if let Ok(token) = name.ident_token() {
                        self.expect_range(token.text_range(), SnippetHost::Expression, scope, None);
                    }
                }
            }
            AnySvelteBlock::SvelteBogusBlock(bogus) => self.expect_all(bogus.syntax(), scope),
        }
    }

    fn declare_markup_name(&mut self, token: &HtmlSyntaxToken, kind: SymbolKind, scope: ScopeId) {
        let name = token.token_text_trimmed();
        let range = token.text_trimmed_range();
        self.builder.add_symbol(NewSymbol {
            semantic_name: name.clone().into(),
            name,
            range,
            declaration: range,
            snippet: None,
            scope,
            kind,
            declares_value: true,
            declares_type: false,
            declares_namespace: false,
        });
    }

    /// Declares the name after `then` or `catch`, which the host keeps as text.
    ///
    /// A single identifier is declared directly. Any other pattern opens the
    /// branch, because its names cannot be enumerated without parsing it, and
    /// every identifier-like word in it becomes an unknowable reference, so
    /// that a default value such as `fallback` in `{ data = fallback }` keeps
    /// the declaration it refers to from being reported as unused.
    fn declare_await_name(&mut self, name: &HtmlTextExpression, kind: SymbolKind, branch: ScopeId) {
        let Ok(token) = name.html_literal_token() else {
            return;
        };
        let text = token.text_trimmed();
        if text.is_empty() {
            return;
        }
        if is_identifier(text) {
            self.declare_markup_name(&token, kind, branch);
            return;
        }
        self.builder
            .open(branch, Namespace::Value, OpenReason::Unparsed);
        let start = token.text_trimmed_range().start();
        let pattern = token.token_text_trimmed();
        for (offset, word) in identifier_words(text) {
            let relative = TextRange::at(
                TextSize::from(offset),
                TextSize::from(word.len() as u32),
            );
            self.template.markup_refs.push(MarkupRef {
                name: pattern.clone().slice(relative),
                range: relative + start,
                site: RefSite::Pattern,
                access: Access::Read,
                scope: branch,
            });
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum DirectiveKind {
    /// `bind:`, which reads and writes the name or expression it binds.
    Bind,
    /// `class:` and `style:`, which read the name they toggle.
    ReadsName,
    /// `use:`, `transition:`, `in:`, `out:`, and `animate:`, whose name is
    /// the function they call.
    NamesFunction,
}

fn directive_parts(
    directive: &AnySvelteDirective,
) -> Option<(DirectiveKind, SvelteDirectiveValue)> {
    Some(match directive {
        AnySvelteDirective::SvelteBindDirective(directive) => {
            (DirectiveKind::Bind, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteClassDirective(directive) => {
            (DirectiveKind::ReadsName, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteStyleDirective(directive) => {
            (DirectiveKind::ReadsName, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteUseDirective(directive) => {
            (DirectiveKind::NamesFunction, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteTransitionDirective(directive) => {
            (DirectiveKind::NamesFunction, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteInDirective(directive) => {
            (DirectiveKind::NamesFunction, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteOutDirective(directive) => {
            (DirectiveKind::NamesFunction, directive.value().ok()?)
        }
        AnySvelteDirective::SvelteAnimateDirective(directive) => {
            (DirectiveKind::NamesFunction, directive.value().ok()?)
        }
    })
}

/// Returns the token of a directive name that is a single identifier.
fn property_name_token(property: &AnySvelteBindingProperty) -> Option<HtmlSyntaxToken> {
    let token = match property {
        AnySvelteBindingProperty::SvelteName(name) => name.ident_token().ok()?,
        AnySvelteBindingProperty::SvelteLiteral(literal) => literal.value_token().ok()?,
        AnySvelteBindingProperty::SvelteMemberProperty(_) => return None,
    };
    is_identifier(token.text_trimmed()).then_some(token)
}

/// Returns the token of the first name of a directive name: `tooltip` for
/// `use:tooltip.show`.
fn property_root_token(property: &AnySvelteBindingProperty) -> Option<HtmlSyntaxToken> {
    match property {
        AnySvelteBindingProperty::SvelteMemberProperty(member) => {
            let mut object = member.object().ok()?;
            loop {
                object = match object {
                    AnySvelteMemberObject::SvelteMemberProperty(member) => member.object().ok()?,
                    AnySvelteMemberObject::SvelteName(name) => return name.ident_token().ok(),
                };
            }
        }
        property => property_name_token(property),
    }
}

fn component_token(name: &AnyHtmlTagName) -> Option<HtmlSyntaxToken> {
    match name {
        AnyHtmlTagName::HtmlComponentName(component) => component.value_token().ok(),
        AnyHtmlTagName::HtmlMemberName(member) => component_object_token(&member.object().ok()?),
        AnyHtmlTagName::HtmlTagName(_) => None,
    }
}

fn component_object_token(name: &AnyHtmlComponentObjectName) -> Option<HtmlSyntaxToken> {
    match name {
        AnyHtmlComponentObjectName::HtmlComponentName(component) => component.value_token().ok(),
        AnyHtmlComponentObjectName::HtmlMemberName(member) => {
            component_object_token(&member.object().ok()?)
        }
        AnyHtmlComponentObjectName::HtmlTagName(tag) => tag.value_token().ok(),
    }
}

fn has_static_value(attributes: &HtmlAttributeList, name: &str, value: &str) -> bool {
    let Some(AnyHtmlAttribute::HtmlAttribute(attribute)) = attributes.find_attribute_by_name(name)
    else {
        return false;
    };
    attribute
        .initializer()
        .and_then(|initializer| initializer.value().ok())
        .and_then(|value| value.as_html_string().cloned())
        .and_then(|string| string.inner_string_text().ok())
        .is_some_and(|text| text.text() == value)
}

/// Returns whether `text` is a JavaScript identifier.
pub(crate) fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first == '$' || first.is_alphabetic())
        && chars.all(|char| char == '_' || char == '$' || char.is_alphanumeric())
}

/// Returns each identifier-like word in `text` with its byte offset, skipping
/// words that follow a `.` and are therefore property names.
fn identifier_words(text: &str) -> impl Iterator<Item = (u32, &str)> {
    let mut words = Vec::new();
    let mut start = None;
    let mut previous = None;
    let mut before_word = None;
    for (index, char) in text.char_indices() {
        let continues = char == '_' || char == '$' || char.is_alphanumeric();
        match start {
            Some(_) if continues => {}
            Some(word_start) => {
                words.push((word_start, index, before_word));
                start = None;
            }
            None if continues && !char.is_ascii_digit() => {
                start = Some(index);
                before_word = previous;
            }
            None => {}
        }
        if !char.is_whitespace() {
            previous = Some(char);
        }
    }
    if let Some(word_start) = start {
        words.push((word_start, text.len(), before_word));
    }
    words
        .into_iter()
        .filter(|(_, _, before)| *before != Some('.'))
        .map(move |(start, end, _)| (start as u32, &text[start..end]))
}
