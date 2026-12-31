use crate::embed::EmbedContent;
use crate::embed::html::{
    EmbedBlockKind, EmbedCandidate, EmbedDetectorsRegistry, EmbedMatch, GuestLanguage,
    SvelteBlockKind,
};
use crate::file_handlers::html::{EmbedParseContext, ParsedEmbed, is_component_element};
use crate::file_handlers::{DocumentFileSource, ParseEmbedResult, ParseEmbeddedParams};
use biome_css_parser::{CssModulesKind, parse_css_with_offset_and_cache};
use biome_css_syntax::{AnyCssRoot, CssFunction, CssLanguage, CssString};
use biome_html_syntax::{
    AnyAstroDirective, AnySvelteAwaitClauses, AnySvelteBlock, AnySvelteBlockItem,
    AnySvelteDirective, AnySvelteDirectiveInitializerClause, AstroEmbeddedContent, HtmlAttribute,
    HtmlAttributeInitializerClause, HtmlAttributeSingleTextExpression, HtmlDoubleTextExpression,
    HtmlElement, HtmlRoot, HtmlSingleTextExpression, HtmlSpreadAttribute, HtmlTextExpression,
    SvelteAttachAttribute, SvelteName, VueDirective, VueVBindShorthandDirective,
    VueVForDefaultBinding, VueVForValue, VueVOnShorthandDirective, VueVSlotShorthandDirective,
};
use biome_js_parser::parse_js_with_offset_and_cache;
use biome_js_syntax::JsLanguage;
use biome_json_parser::parse_json_with_offset_and_cache;
use biome_json_syntax::JsonLanguage;
use biome_languages::css::{CssEmbeddingKind, EmbeddingHtmlKind, EmbeddingStyleApplicability};
use biome_languages::html::{HtmlTextExpressions, HtmlVariant};
use biome_languages::javascript::{JsEmbeddingKind, SvelteEmbeddingKind, SvelteFileKind};
use biome_languages::{CssFileSource, HtmlFileSource, JsFileSource, JsonFileSource};
use biome_parser::AnyParse;
use biome_rowan::{AstNode, AstNodeList, AstSeparatedList};

pub(crate) fn parse_embedded_nodes(params: ParseEmbeddedParams) -> ParseEmbedResult {
    let ParseEmbeddedParams {
        any_parse,
        path,
        file_source,
        settings,
        node_cache,
        ..
    } = params;
    let mut nodes = Vec::new();
    let html_root: HtmlRoot = any_parse.tree();
    let Some(file_source) = file_source.to_html_file_source() else {
        return ParseEmbedResult::default();
    };

    let doc_file_source = DocumentFileSource::Html(file_source);

    let mut ctx = EmbedParseContext {
        cache: node_cache,
        biome_path: path,
        host_file_source: &file_source,
        settings,
    };

    match file_source.variant() {
        HtmlVariant::Standard(text_expression) => {
            for element in html_root.syntax().descendants() {
                // Element-level embeds via registry
                if let Some(html_element) = HtmlElement::cast_ref(&element)
                    && let Some(candidate) = build_html_candidate(&html_element)
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // Text expressions via registry
                match text_expression {
                    HtmlTextExpressions::Single => {
                        if let Some(text_expression) = HtmlSingleTextExpression::cast_ref(&element)
                            && let Some(expression) = text_expression.expression()
                            && let Some(candidate) = build_text_expression_candidate(&expression)
                        {
                            ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                        }
                    }

                    HtmlTextExpressions::Double => {
                        if let Some(text_expression) = HtmlDoubleTextExpression::cast_ref(&element)
                            && let Ok(expression) = text_expression.expression()
                            && let Some(candidate) = build_text_expression_candidate(&expression)
                        {
                            ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                        }
                    }
                    HtmlTextExpressions::None => {}
                }
            }
        }

        HtmlVariant::Astro => {
            for element in html_root.syntax().descendants() {
                // Astro frontmatter → registry
                if let Some(astro_content) = AstroEmbeddedContent::cast_ref(&element)
                    && let Some(candidate) = build_astro_frontmatter_candidate(&astro_content)
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // Text expressions via registry
                if let Some(text_expression) = HtmlSingleTextExpression::cast_ref(&element)
                    && let Some(expression) = text_expression.expression()
                    && let Some(candidate) = build_text_expression_candidate(&expression)
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // HTML elements (script/style) → registry
                if let Some(html_element) = HtmlElement::cast_ref(&element)
                    && let Some(candidate) = build_html_candidate(&html_element)
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // Astro directives: class:list={...}, define:vars={...}, etc.
                if let Some(directive) = AnyAstroDirective::cast_ref(&element)
                    && let Some(initializer) = directive.initializer()
                    && let Some(candidate) = build_attribute_expression_candidate(
                        &initializer,
                        directive.as_astro_class_directive().is_some(),
                    )
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // Plain HTML attributes with expression values: class={expr}, id={expr}, etc.
                if let Some(attr) = HtmlAttribute::cast_ref(&element)
                    && let Some(initializer) = attr.initializer()
                    && let Some(candidate) = build_attribute_expression_candidate(
                        &initializer,
                        attr.name()
                            .ok()
                            .and_then(|name| name.value_token().ok())
                            .is_some_and(|token| token.text_trimmed() == "class"),
                    )
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // Shorthand attributes: <MyComponent {text} /> (Astro shorthand syntax)
                if let Some(attr) = HtmlAttributeSingleTextExpression::cast_ref(&element)
                    && !attr.syntax().parent().is_some_and(|parent| {
                        HtmlAttributeInitializerClause::can_cast(parent.kind())
                    })
                    && let Ok(expression) = attr.expression()
                    && let Some(candidate) = build_text_expression_candidate(&expression)
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }

                // Spread attributes: <input {...props}>
                if let Some(spread) = HtmlSpreadAttribute::cast_ref(&element)
                    && let Ok(expression) = spread.argument()
                    && let Some(candidate) = build_text_expression_candidate(&expression)
                {
                    ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
                }
            }
        }
        HtmlVariant::Vue => {
            // Two-pass: collect elements + expressions, then process
            let mut elements = vec![];
            let mut snippet_expressions = vec![];
            let mut v_for_values = vec![];
            for element in html_root.syntax().descendants() {
                if let Some(text_expression) = HtmlDoubleTextExpression::cast_ref(&element) {
                    snippet_expressions.push(text_expression);
                }

                if let Some(value) = VueVForValue::cast_ref(&element) {
                    v_for_values.push(value);
                }

                if let Some(element) = HtmlElement::cast_ref(&element) {
                    elements.push(element);
                }
            }

            // Pass 1: elements via registry, collecting JS file sources
            let mut embedded_file_source = JsFileSource::js_module();
            let mut css_v_bind_candidates = vec![];
            let mut generic_candidates = vec![];
            for element in elements {
                if let Some(candidate) = build_html_candidate(&element)
                    && let Some(parsed) = ctx.detect_and_parse(&candidate, &doc_file_source, None)
                {
                    let ParsedEmbed {
                        node: (parse, content, file_source),
                        js_file_source,
                    } = parsed;
                    if let Some(js_fs) = js_file_source {
                        embedded_file_source = merge_js_file_source(embedded_file_source, js_fs);

                        if js_fs.is_typescript()
                            && let Some(candidate) = build_vue_generic_candidate(&element)
                        {
                            generic_candidates.push(candidate);
                        }
                    }
                    if file_source.to_css_file_source().is_some() {
                        css_v_bind_candidates
                            .extend(build_vue_css_v_bind_candidates(&parse, &content));
                    }
                    nodes.push((parse, content, file_source));
                }
            }

            for candidate in generic_candidates {
                ctx.parse_and_push(
                    &candidate,
                    &doc_file_source,
                    Some(embedded_file_source),
                    &mut nodes,
                );
            }

            for candidate in css_v_bind_candidates {
                ctx.parse_and_push(
                    &candidate,
                    &doc_file_source,
                    Some(embedded_file_source),
                    &mut nodes,
                );
            }

            // Pass 2: text expressions via registry using merged embedded_file_source
            for snippet in snippet_expressions {
                if let Ok(expression) = snippet.expression()
                    && let Some(candidate) = build_text_expression_candidate(&expression)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }
            }

            // The iterable of each `v-for`, and the default values of its
            // bindings, as in `{ item = fallback } in items`.
            for value in v_for_values {
                let iterable = value
                    .expression()
                    .ok()
                    .and_then(|expression| build_text_expression_candidate(&expression));
                let defaults = value
                    .syntax()
                    .descendants()
                    .filter_map(VueVForDefaultBinding::cast)
                    .filter_map(|binding| binding.default().ok())
                    .filter_map(|expression| build_vue_v_for_default_candidate(&expression));
                for candidate in iterable.into_iter().chain(defaults) {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }
            }

            // Pass 3: directive attributes via registry using merged embedded_file_source
            for element in html_root.syntax().descendants() {
                // Handle @click shorthand (VueVOnShorthandDirective)
                if let Some(directive) = VueVOnShorthandDirective::cast_ref(&element)
                    && let Some(initializer) = directive.initializer()
                    && let Some(candidate) =
                        build_vue_directive_candidate(&initializer, true, false, false)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }

                // Handle :prop shorthand (VueVBindShorthandDirective)
                if let Some(directive) = VueVBindShorthandDirective::cast_ref(&element)
                    && let Some(initializer) = directive.initializer()
                    && let Some(candidate) = build_vue_directive_candidate(
                        &initializer,
                        false,
                        directive
                            .arg()
                            .ok()
                            .and_then(|arg| arg.arg())
                            .and_then(|arg| arg.as_vue_static_argument().cloned())
                            .and_then(|arg| arg.name_token().ok())
                            .is_some_and(|name| name.text_trimmed() == "class"),
                        false,
                    )
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }

                // Handle #slot shorthand (VueVSlotShorthandDirective)
                if let Some(directive) = VueVSlotShorthandDirective::cast_ref(&element)
                    && let Some(initializer) = directive.initializer()
                    && let Some(candidate) =
                        build_vue_directive_candidate(&initializer, false, false, true)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }

                // Handle full directives (v-on:, v-bind:, v-if, v-show, etc.)
                if let Some(directive) = VueDirective::cast_ref(&element)
                    && let Some(initializer) = directive.initializer()
                {
                    let is_v_on = directive
                        .name_token()
                        .is_ok_and(|t| t.text_trimmed() == "v-on" && directive.arg().is_some());
                    let is_class_attribute = directive
                        .name_token()
                        .is_ok_and(|name| name.text_trimmed() == "v-bind")
                        && directive
                            .arg()
                            .and_then(|arg| arg.arg())
                            .and_then(|arg| arg.as_vue_static_argument().cloned())
                            .and_then(|arg| arg.name_token().ok())
                            .is_some_and(|name| name.text_trimmed() == "class");
                    let is_v_slot = directive
                        .name_token()
                        .is_ok_and(|name| name.text_trimmed() == "v-slot");
                    if let Some(candidate) = build_vue_directive_candidate(
                        &initializer,
                        is_v_on,
                        is_class_attribute,
                        is_v_slot,
                    ) {
                        ctx.parse_and_push(
                            &candidate,
                            &doc_file_source,
                            Some(embedded_file_source),
                            &mut nodes,
                        );
                    }
                }
            }
        }
        HtmlVariant::Svelte => {
            // Two-pass: collect elements + expressions, then process
            let mut elements = vec![];
            let mut snippet_expressions = vec![];
            for element in html_root.syntax().descendants() {
                if let Some(text_expression) = HtmlSingleTextExpression::cast_ref(&element) {
                    snippet_expressions.push(text_expression);
                }

                if let Some(element) = HtmlElement::cast_ref(&element) {
                    elements.push(element);
                }
            }

            // Pass 1: elements via registry, collecting JS file sources
            let component_file_source = svelte_component_file_source(&elements);
            let mut embedded_file_source = component_file_source;
            let mut generic_candidates = vec![];
            for element in elements {
                let script_file_source = (component_file_source.is_typescript()
                    && is_svelte_component_script(&element))
                .then_some(component_file_source);
                if let Some(candidate) = build_html_candidate(&element)
                    && let Some(parsed) =
                        ctx.detect_and_parse(&candidate, &doc_file_source, script_file_source)
                {
                    if let Some(js_fs) = parsed.js_file_source {
                        embedded_file_source = merge_js_file_source(embedded_file_source, js_fs);

                        if js_fs.is_typescript()
                            && let Some(candidate) = build_svelte_generic_candidate(&element)
                        {
                            generic_candidates.push(candidate);
                        }
                    }
                    nodes.push(parsed.node);
                }
            }

            for candidate in generic_candidates {
                ctx.parse_and_push(
                    &candidate,
                    &doc_file_source,
                    Some(embedded_file_source),
                    &mut nodes,
                );
            }

            // Pass 2: text expressions via registry using merged embedded_file_source
            for snippet in snippet_expressions {
                if let Some(expression) = snippet.expression()
                    && let Some(candidate) = build_svelte_mustache_candidate(&expression)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }
            }

            // Pass 3: control flow blocks via registry
            parse_svelte_blocks(
                &mut nodes,
                &html_root,
                doc_file_source,
                &mut ctx,
                embedded_file_source,
            );

            // Pass 4: directive attributes and attributes which initializer is a text expression
            for element in html_root.syntax().descendants() {
                // Handle special Svelte directives (bind:, class:, etc.)
                if let Some(directive) = AnySvelteDirective::cast_ref(&element) {
                    for candidate in build_svelte_directive_candidates(&directive) {
                        ctx.parse_and_push(
                            &candidate,
                            &doc_file_source,
                            Some(embedded_file_source),
                            &mut nodes,
                        );
                    }
                }

                if let Some(attr) = HtmlAttribute::cast_ref(&element)
                    && let Some(initializer) = attr.initializer()
                    && let Some(candidate) = build_attribute_expression_candidate(
                        &initializer,
                        attr.name()
                            .ok()
                            .and_then(|name| name.value_token().ok())
                            .is_some_and(|token| token.text_trimmed() == "class"),
                    )
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }

                // Shorthand attributes, such as <MyComponent {text} />, and mustaches in
                // quoted attribute values, such as class="item {text}"
                if let Some(attr) = HtmlAttributeSingleTextExpression::cast_ref(&element)
                    && !attr.syntax().parent().is_some_and(|parent| {
                        HtmlAttributeInitializerClause::can_cast(parent.kind())
                    })
                    && let Ok(expression) = attr.expression()
                    && let Some(candidate) = build_svelte_mustache_candidate(&expression)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }

                if let Some(attach) = SvelteAttachAttribute::cast_ref(&element)
                    && let Ok(expression) = attach.expression()
                    && let Some(candidate) = build_text_expression_candidate(&expression)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }

                // Spread attributes: <input {...props} />
                if let Some(spread) = HtmlSpreadAttribute::cast_ref(&element)
                    && let Ok(expression) = spread.argument()
                    && let Some(candidate) = build_text_expression_candidate(&expression)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        &mut nodes,
                    );
                }
            }
        }
        // TODO: Angular support
        HtmlVariant::Angular => {}
    }

    for element in html_root.syntax().descendants().skip(1) {
        if let Some(attribute) = HtmlAttribute::cast_ref(&element)
            && let Some(candidate) = build_attribute_candidate(&attribute, file_source.variant())
        {
            ctx.parse_and_push(&candidate, &doc_file_source, None, &mut nodes);
        }
    }

    ParseEmbedResult { nodes }
}

// Pass 3: control flow blocks via registry
fn parse_svelte_blocks(
    nodes: &mut Vec<(AnyParse, EmbedContent, DocumentFileSource)>,
    html_root: &HtmlRoot,
    doc_file_source: DocumentFileSource,
    ctx: &mut EmbedParseContext,
    embedded_file_source: JsFileSource,
) {
    for element in html_root.syntax().descendants() {
        let Some(svelte_block) = AnySvelteBlock::cast_ref(&element) else {
            continue;
        };

        match &svelte_block {
            AnySvelteBlock::SvelteAwaitBlock(await_block) => {
                let mut candidates = Vec::new();
                if let Ok(opening_block) = await_block.opening_block() {
                    if let Ok(expression) = opening_block.expression() {
                        candidates.extend(build_svelte_text_expression_candidate(
                            &expression,
                            &svelte_block,
                        ));
                    }
                    let opening_name = opening_block
                        .then_clause()
                        .and_then(|clause| clause.name())
                        .or_else(|| {
                            opening_block
                                .catch_clause()
                                .and_then(|clause| clause.name())
                        });
                    candidates.extend(opening_name.as_ref().and_then(|name| {
                        build_svelte_binding_candidate(name, SvelteBlockKind::AwaitBinding)
                    }));
                }
                for clause in await_block.clauses() {
                    let name = match clause {
                        AnySvelteAwaitClauses::SvelteAwaitThenBlock(then_block) => {
                            then_block.name()
                        }
                        AnySvelteAwaitClauses::SvelteAwaitCatchBlock(catch_block) => {
                            catch_block.name()
                        }
                        AnySvelteAwaitClauses::SvelteBogusBlock(_) => None,
                    };
                    candidates.extend(name.as_ref().and_then(|name| {
                        build_svelte_binding_candidate(name, SvelteBlockKind::AwaitBinding)
                    }));
                }
                for candidate in &candidates {
                    ctx.parse_and_push(
                        candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }
            AnySvelteBlock::SvelteBogusBlock(_) => {}
            AnySvelteBlock::SvelteConstBlock(const_block) => {
                if let Ok(expression) = const_block.expression()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&expression, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }
            AnySvelteBlock::SvelteDeclarationBlock(declaration_block) => {
                if let Ok(declaration) = declaration_block.declaration()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&declaration, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }

            AnySvelteBlock::SvelteDebugBlock(debug_block) => {
                for name in debug_block.bindings().iter().flatten() {
                    if let Some(candidate) = build_svelte_name_candidate(&name) {
                        ctx.parse_and_push(
                            &candidate,
                            &doc_file_source,
                            Some(embedded_file_source),
                            nodes,
                        );
                    }
                }
            }
            AnySvelteBlock::SvelteEachBlock(each_block) => {
                if let Ok(opening_block) = each_block.opening_block() {
                    if let Ok(expression) = opening_block.list()
                        && let Some(candidate) =
                            build_svelte_text_expression_candidate(&expression, &svelte_block)
                    {
                        ctx.parse_and_push(
                            &candidate,
                            &doc_file_source,
                            Some(embedded_file_source),
                            nodes,
                        );
                    }

                    match opening_block.item() {
                        Some(AnySvelteBlockItem::SvelteEachBindingClause(binding)) => {
                            if let Ok(clause) = binding.clause()
                                && let Some(candidate) = build_svelte_binding_candidate(
                                    &clause,
                                    SvelteBlockKind::EachBinding,
                                )
                            {
                                ctx.parse_and_push(
                                    &candidate,
                                    &doc_file_source,
                                    Some(embedded_file_source),
                                    nodes,
                                );
                            }
                        }
                        Some(AnySvelteBlockItem::SvelteEachKeyedItem(item)) => {
                            if let Some(key) = item.key()
                                && let Ok(expression) = key.expression()
                                && let Some(candidate) = build_svelte_text_expression_candidate(
                                    &expression,
                                    &svelte_block,
                                )
                            {
                                ctx.parse_and_push(
                                    &candidate,
                                    &doc_file_source,
                                    Some(embedded_file_source),
                                    nodes,
                                );
                            }
                        }
                        None => {}
                    }
                }
            }
            AnySvelteBlock::SvelteHtmlBlock(html_block) => {
                if let Ok(expression) = html_block.expression()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&expression, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }
            AnySvelteBlock::SvelteIfBlock(if_block) => {
                if let Ok(opening_block) = if_block.opening_block()
                    && let Ok(expression) = opening_block.expression()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&expression, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }

                for else_if_clause in if_block.else_if_clauses() {
                    if let Ok(expression) = else_if_clause.expression()
                        && let Some(candidate) =
                            build_svelte_text_expression_candidate(&expression, &svelte_block)
                    {
                        ctx.parse_and_push(
                            &candidate,
                            &doc_file_source,
                            Some(embedded_file_source),
                            nodes,
                        );
                    }
                }
            }
            AnySvelteBlock::SvelteKeyBlock(key_block) => {
                if let Ok(opening_block) = key_block.opening_block()
                    && let Ok(expression) = opening_block.expression()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&expression, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }
            AnySvelteBlock::SvelteRenderBlock(render_block) => {
                if let Ok(expression) = render_block.expression()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&expression, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }
            AnySvelteBlock::SvelteSnippetBlock(snippet_block) => {
                if let Ok(opening_block) = snippet_block.opening_block()
                    && let Ok(expression) = opening_block.expression()
                    && let Some(candidate) =
                        build_svelte_text_expression_candidate(&expression, &svelte_block)
                {
                    ctx.parse_and_push(
                        &candidate,
                        &doc_file_source,
                        Some(embedded_file_source),
                        nodes,
                    );
                }
            }
        }
    }
}

/// Build an `EmbedCandidate::Directive` from a Svelte directive initializer clause.
///
/// Svelte directives use curly brace text expressions (`on:click={handler}`).
/// The JS content is the literal token inside the expression node.
fn build_svelte_directive_candidates(directive: &AnySvelteDirective) -> Vec<EmbedCandidate> {
    let Some(initializer) = directive.initializer() else {
        return Vec::new();
    };

    match initializer {
        AnySvelteDirectiveInitializerClause::HtmlAttributeInitializerClause(initializer) => {
            build_attribute_expression_candidate(&initializer, false)
                .into_iter()
                .collect()
        }
        AnySvelteDirectiveInitializerClause::SvelteBindFunctionBindingInitializerClause(
            initializer,
        ) => {
            let Ok(value) = initializer.value() else {
                return Vec::new();
            };

            let mut candidates = Vec::new();
            if let Ok(get) = value.get()
                && let Some(candidate) = build_text_expression_directive_candidate(&get)
            {
                candidates.push(candidate);
            }
            if let Ok(set) = value.set()
                && let Some(candidate) = build_text_expression_directive_candidate(&set)
            {
                candidates.push(candidate);
            }
            candidates
        }
    }
}

fn build_text_expression_directive_candidate(
    expression: &HtmlTextExpression,
) -> Option<EmbedCandidate> {
    let content_token = expression.html_literal_token().ok()?;

    Some(EmbedCandidate::Directive {
        content: EmbedContent {
            element_range: expression.range(),
            content_range: content_token.text_range(),
            content_offset: content_token.text_range().start(),
            text: content_token.token_text(),
        },
        is_event_handler: false,
        is_class_attribute: false,
        is_slot_props: false,
        is_generics_list: false,
    })
}

/// Build an `EmbedCandidate::Directive` from an initializer clause containing
/// a curly brace text expression (`attr={expr}`).
///
/// Used by both Astro and Svelte attribute expression extraction.
/// Returns `None` if the initializer does not contain a text expression.
fn build_attribute_expression_candidate(
    initializer: &HtmlAttributeInitializerClause,
    is_class_attribute: bool,
) -> Option<EmbedCandidate> {
    let value_node = initializer.value().ok()?;
    let text_expression = value_node.as_html_attribute_single_text_expression()?;
    let expression = text_expression.expression().ok()?;
    let content_token = expression.html_literal_token().ok()?;

    Some(EmbedCandidate::Directive {
        content: EmbedContent {
            element_range: expression.range(),
            content_range: content_token.text_range(),
            content_offset: content_token.text_range().start(),
            text: content_token.token_text(),
        },
        is_event_handler: false,
        is_class_attribute,
        is_slot_props: false,
        is_generics_list: false,
    })
}

/// Build an `EmbedCandidate::Frontmatter` from Astro's `---` block.
fn build_astro_frontmatter_candidate(element: &AstroEmbeddedContent) -> Option<EmbedCandidate> {
    let content_token = element.content_token()?;
    let content_range = content_token.text_trimmed_range();

    Some(EmbedCandidate::Frontmatter {
        content: EmbedContent {
            element_range: element.range(),
            content_range,
            content_offset: content_range.start(),
            text: content_token.token_text_trimmed(),
        },
    })
}

/// Builds a text-expression candidate whose content is the single identifier
/// wrapped by a `SvelteName`. Used for constructs like `{@debug a, b, c}`
/// where each listed name is a reference to an existing binding.
fn build_svelte_name_candidate(svelte_name: &SvelteName) -> Option<EmbedCandidate> {
    let token = svelte_name.ident_token().ok()?;
    Some(EmbedCandidate::TextExpression {
        content: EmbedContent {
            element_range: token.text_trimmed_range(),
            content_range: token.text_range(),
            content_offset: token.text_range().start(),
            text: token.token_text(),
        },
        block_kind: EmbedBlockKind::Neutral,
    })
}

/// Builds the candidate for a binding that a Svelte block declares, such as
/// the clause after `as` in an each block or the name after `then` in an await
/// block.
fn build_svelte_binding_candidate(
    expression: &HtmlTextExpression,
    kind: SvelteBlockKind,
) -> Option<EmbedCandidate> {
    let content_token = expression.html_literal_token().ok()?;
    Some(EmbedCandidate::TextExpression {
        content: EmbedContent {
            element_range: expression.range(),
            content_range: content_token.text_range(),
            content_offset: content_token.text_range().start(),
            text: content_token.token_text(),
        },
        block_kind: EmbedBlockKind::Svelte(kind),
    })
}

fn build_svelte_text_expression_candidate(
    expression: &HtmlTextExpression,
    svelte_block: &AnySvelteBlock,
) -> Option<EmbedCandidate> {
    let content_token = expression.html_literal_token().ok()?;
    Some(EmbedCandidate::TextExpression {
        content: EmbedContent {
            element_range: expression.range(),
            content_range: content_token.text_range(),
            content_offset: content_token.text_range().start(),
            text: content_token.token_text(),
        },
        block_kind: EmbedBlockKind::from(svelte_block),
    })
}

/// Build an `EmbedCandidate::Directive` from a Vue directive initializer clause.
///
/// Vue directives use quoted string values (`@click="handler()"`).
/// The JS content is the text inside the quotes.
fn build_vue_directive_candidate(
    initializer: &HtmlAttributeInitializerClause,
    is_event_handler: bool,
    is_class_attribute: bool,
    is_slot_props: bool,
) -> Option<EmbedCandidate> {
    let value_node = initializer.value().ok()?;
    let html_string = value_node.as_html_string()?;
    let content_token = html_string.value_token().ok()?;
    let inner_text = html_string.inner_string_text().ok()?;
    let content_range = inner_text.source_range(content_token.text_range());

    Some(EmbedCandidate::Directive {
        content: EmbedContent {
            element_range: initializer.range(),
            content_range,
            content_offset: content_range.start(),
            text: inner_text,
        },
        is_event_handler,
        is_class_attribute,
        is_slot_props,
        is_generics_list: false,
    })
}

/// Builds a type-parameter candidate from the `generic` attribute of a Vue
/// `<script setup>` element.
fn build_vue_generic_candidate(element: &HtmlElement) -> Option<EmbedCandidate> {
    element.find_attribute_by_name("setup")?;
    build_generic_candidate(element, "generic")
}

/// Builds a type-parameter candidate from the `generics` attribute of a Svelte
/// `<script>` element.
fn build_svelte_generic_candidate(element: &HtmlElement) -> Option<EmbedCandidate> {
    build_generic_candidate(element, "generics")
}

fn build_generic_candidate(element: &HtmlElement, attribute_name: &str) -> Option<EmbedCandidate> {
    if !element.is_script_tag() {
        return None;
    }
    let attribute = element.find_attribute_by_name(attribute_name)?;
    let initializer = attribute.as_html_attribute()?.initializer()?;
    let html_string = initializer.value().ok()?.as_html_string()?.clone();
    let content_token = html_string.value_token().ok()?;
    let inner_text = html_string.inner_string_text().ok()?;
    let content_range = inner_text.source_range(content_token.text_range());

    Some(EmbedCandidate::Directive {
        content: EmbedContent {
            element_range: initializer.range(),
            content_range,
            content_offset: content_range.start(),
            text: inner_text,
        },
        is_event_handler: false,
        is_class_attribute: false,
        is_slot_props: false,
        is_generics_list: true,
    })
}

/// Build an `EmbedCandidate::TextExpression` from an `HtmlTextExpression`.
///
/// This is the inner expression node (the JS code inside `{ }` or `{{ }}`).
/// The caller extracts it from the outer wrapper (`HtmlSingleTextExpression`,
/// `HtmlDoubleTextExpression`, or control flow block).
fn build_text_expression_candidate(expression: &HtmlTextExpression) -> Option<EmbedCandidate> {
    let content_token = expression.html_literal_token().ok()?;
    Some(EmbedCandidate::TextExpression {
        content: EmbedContent {
            element_range: expression.range(),
            content_range: content_token.text_range(),
            content_offset: content_token.text_range().start(),
            text: content_token.token_text(),
        },
        block_kind: EmbedBlockKind::Neutral,
    })
}

/// Build an `EmbedCandidate::TextExpression` from the default value of a Vue
/// `v-for` binding, such as `fallback` in `{ item = fallback } in items`.
///
/// The content keeps the whitespace around the value, which is trivia of its
/// token, so that its range is the one the HTML formatter uses for every text
/// expression.
fn build_vue_v_for_default_candidate(expression: &HtmlTextExpression) -> Option<EmbedCandidate> {
    let content_token = expression.html_literal_token().ok()?;
    Some(EmbedCandidate::TextExpression {
        content: EmbedContent {
            element_range: expression.range(),
            content_range: content_token.text_range(),
            content_offset: content_token.text_range().start(),
            text: content_token.token_text(),
        },
        block_kind: EmbedBlockKind::Neutral,
    })
}

/// Build an `EmbedCandidate::TextExpression` from an `HtmlTextExpression` in a
/// Svelte template, recording whether Svelte renders its value as text.
fn build_svelte_mustache_candidate(expression: &HtmlTextExpression) -> Option<EmbedCandidate> {
    let mut candidate = build_text_expression_candidate(expression)?;
    if expression.is_svelte_text_interpolation()
        && let EmbedCandidate::TextExpression { block_kind, .. } = &mut candidate
    {
        *block_kind = EmbedBlockKind::SvelteTextInterpolation;
    }
    Some(candidate)
}

fn build_attribute_candidate(
    attribute: &HtmlAttribute,
    host_variant: &HtmlVariant,
) -> Option<EmbedCandidate> {
    let name = attribute
        .name()
        .ok()?
        .value_token()
        .ok()?
        .token_text_trimmed();

    if matches!(host_variant, HtmlVariant::Astro | HtmlVariant::Svelte)
        && is_component_element(attribute)
    {
        return None;
    }

    let value = attribute.initializer()?.value().ok()?;
    let html_string = value.as_html_string()?;
    let value_token = html_string.value_token().ok()?;
    let text = html_string.inner_string_text().ok()?;
    let content_range = text.source_range(value_token.text_range());

    Some(EmbedCandidate::Attribute {
        name,
        content: EmbedContent {
            element_range: attribute.range(),
            content_range,
            content_offset: content_range.start(),
            text,
        },
    })
}

/// Build an `EmbedCandidate::Element` from an `HtmlElement`.
/// Returns `None` if the element has no embedded content or has multiple children (error).
fn build_html_candidate(element: &HtmlElement) -> Option<EmbedCandidate> {
    // Multiple children is likely an error — skip
    if element.children().len() > 1 {
        return None;
    }

    // Astro emits the children of `is:raw` verbatim, so they are not a guest language.
    if element.has_astro_is_raw() {
        return None;
    }

    let tag_name = element.tag_name()?;

    let attributes: Vec<_> = element
        .opening_element()
        .ok()
        .into_iter()
        .flat_map(|opening| opening.attributes())
        .collect();

    let is_global = attributes
        .iter()
        .filter_map(|attr| attr.as_any_astro_directive())
        .filter_map(|directive| directive.as_astro_is_directive())
        .any(|is_directive| {
            is_directive
                .value()
                .and_then(|value| value.name())
                .is_ok_and(|name| name.token_text_trimmed().as_deref() == Some("global"))
        });

    let attributes: Vec<_> = attributes
        .iter()
        .filter_map(|attr| {
            let html_attr = attr.as_html_attribute()?;
            let name = html_attr
                .name()
                .ok()?
                .value_token()
                .ok()?
                .token_text_trimmed();
            let value = html_attr
                .initializer()
                .and_then(|init| init.value().ok())
                .and_then(|v| v.as_html_string().cloned())
                .and_then(|s| s.inner_string_text().ok());
            Some((name, value))
        })
        .collect();

    // Extract content from HtmlEmbeddedContent child
    let content_child = element.children().iter().next().and_then(|child| {
        let child = child.as_any_html_content()?;
        child.as_html_embedded_content().cloned()
    })?;
    let value_token = content_child.value_token().ok()?;

    Some(EmbedCandidate::Element {
        tag_name,
        attributes,
        is_global,
        content: EmbedContent {
            element_range: content_child.range(),
            content_range: value_token.text_range(),
            content_offset: value_token.text_range().start(),
            // Use full token text (including trivia) to match the untrimmed content_offset.
            // The parser needs text and offset to be consistent.
            text: value_token.token_text(),
        },
    })
}

fn build_vue_css_v_bind_candidates(
    parse: &AnyParse,
    style_content: &EmbedContent,
) -> Vec<EmbedCandidate> {
    let root: AnyCssRoot = parse.tree();
    root.syntax()
        .descendants()
        .skip(1)
        .filter_map(CssFunction::cast)
        .filter_map(|function| build_vue_css_v_bind_candidate(&function, style_content))
        .collect()
}

fn build_vue_css_v_bind_candidate(
    function: &CssFunction,
    style_content: &EmbedContent,
) -> Option<EmbedCandidate> {
    let name = function
        .name()
        .ok()?
        .as_css_identifier()?
        .value_token()
        .ok()?;
    if name.text_trimmed() != "v-bind" {
        return None;
    }

    let items = function.items();
    let string = items
        .syntax()
        .descendants()
        .skip(1)
        .find_map(CssString::cast)
        .filter(|string| string.range() == items.range());
    let (relative_range, text) = if let Some(string) = string {
        let value_token = string.value_token().ok()?;
        let text = string.inner_string_text().ok()?;
        (text.source_range(value_token.text_range()), text)
    } else {
        let range = items.syntax().text_trimmed_range();
        (range, style_content.text.clone().slice(range))
    };
    if relative_range.is_empty() {
        return None;
    }

    let content_range = relative_range + style_content.content_offset;
    Some(EmbedCandidate::TextExpression {
        content: EmbedContent {
            element_range: content_range,
            content_range,
            content_offset: content_range.start(),
            text,
        },
        block_kind: EmbedBlockKind::Neutral,
    })
}

/// Returns the language of the scripts and the template of a Svelte
/// component.
///
/// Svelte compiles every top-level script and the template as TypeScript when
/// the first `<script>` with a `lang` attribute has `lang="ts"`, even if that
/// script is empty or another script declares a different `lang`.
fn svelte_component_file_source(elements: &[HtmlElement]) -> JsFileSource {
    let is_typescript = elements
        .iter()
        .find(|element| element.is_script_tag() && element.find_attribute_by_name("lang").is_some())
        .is_some_and(|element| {
            element.has_attribute_with_value("lang", "ts")
                || element.has_attribute_with_value("lang", "typescript")
        });
    if is_typescript {
        JsFileSource::ts()
    } else {
        JsFileSource::js_module()
    }
}

/// Returns whether `element` is a top-level `<script>` of a Svelte component,
/// whose content Svelte compiles in the language of the component.
///
/// Scripts nested in other elements, such as `<svelte:head>`, are left to the
/// browser, and scripts in a language other than JavaScript or TypeScript keep
/// their own `lang`.
fn is_svelte_component_script(element: &HtmlElement) -> bool {
    let has_js_or_ts_lang = element
        .find_attribute_by_name("lang")
        .and_then(|attribute| attribute.as_html_attribute()?.initializer())
        .and_then(|initializer| {
            initializer
                .value()
                .ok()?
                .as_html_string()?
                .inner_string_text()
                .ok()
        })
        .is_none_or(|lang| {
            let lang = lang.trim();
            lang.is_empty()
                || ["js", "javascript", "ts", "typescript"]
                    .iter()
                    .any(|expected| lang.eq_ignore_ascii_case(expected))
        });
    element.is_javascript_tag()
        && has_js_or_ts_lang
        && element.syntax().parent().is_some_and(|parent| {
            parent.kind() == biome_html_syntax::HtmlSyntaxKind::HTML_ROOT_ITEM_LIST
        })
}

/// Merge two `JsFileSource` values by picking the most permissive one.
///
/// Vue and Svelte files can have multiple `<script>` tags with different
/// `lang` attributes. The merged result is used as the base file source
/// for text expressions and directives, so it must be able to parse any
/// syntax that might appear in the template.
///
/// Hierarchy: Tsx > Ts > Jsx > JsModule > JsScript.
fn merge_js_file_source(a: JsFileSource, b: JsFileSource) -> JsFileSource {
    let ts = a.is_typescript() || b.is_typescript();
    let jsx = a.is_jsx() || b.is_jsx();
    match (ts, jsx) {
        (true, true) => JsFileSource::tsx(),
        (true, false) => JsFileSource::ts(),
        (false, true) => JsFileSource::jsx(),
        (false, false) => JsFileSource::js_module(),
    }
}

fn embedded_css_file_source(
    host_file_source: &HtmlFileSource,
    candidate: &EmbedCandidate,
) -> CssFileSource {
    if matches!(candidate, EmbedCandidate::Attribute { .. }) {
        return CssFileSource::css().with_embedding_kind(CssEmbeddingKind::HtmlStyleAttribute);
    }

    let base = if host_file_source.is_html() {
        CssFileSource::css()
    } else {
        CssFileSource::new_css_modules()
    };

    let embedding_kind = match host_file_source.variant() {
        HtmlVariant::Standard(_) => CssEmbeddingKind::Html(EmbeddingHtmlKind::Html),
        HtmlVariant::Vue => {
            let applicability = if candidate.has_attribute("scoped") {
                EmbeddingStyleApplicability::Local
            } else {
                EmbeddingStyleApplicability::Global
            };
            CssEmbeddingKind::Html(EmbeddingHtmlKind::Vue { applicability })
        }
        HtmlVariant::Astro => {
            let applicability = if candidate.is_css_global() {
                EmbeddingStyleApplicability::Global
            } else {
                EmbeddingStyleApplicability::Local
            };
            CssEmbeddingKind::Html(EmbeddingHtmlKind::Astro { applicability })
        }
        HtmlVariant::Svelte => CssEmbeddingKind::Html(EmbeddingHtmlKind::Svelte {
            applicability: EmbeddingStyleApplicability::Local,
        }),
        // TODO: Angular support
        HtmlVariant::Angular => CssEmbeddingKind::Html(EmbeddingHtmlKind::Html),
    };

    base.with_embedding_kind(embedding_kind)
}

impl EmbedParseContext<'_, '_> {
    /// Runs the detector on a candidate and, if matched, parses the embed.
    /// Returns the raw `ParsedEmbed` for callers that need to inspect the
    /// resolved JS file source before deciding what to do with the node
    /// (the Vue/Svelte element pass that seeds `embedded_file_source`).
    fn detect_and_parse(
        &mut self,
        candidate: &EmbedCandidate,
        doc_file_source: &DocumentFileSource,
        embedded_file_source: Option<JsFileSource>,
    ) -> Option<ParsedEmbed> {
        let embed_match = if let Some(embedded_file_source) = embedded_file_source.as_ref() {
            EmbedMatch {
                guest: GuestLanguage::from_js_source(embedded_file_source),
            }
        } else {
            EmbedDetectorsRegistry::detect_match(candidate, doc_file_source)?
        };
        parse_matched_embed(candidate, &embed_match, self, embedded_file_source)
    }

    /// Detects, parses, and pushes the resulting snippet into `nodes`. This is
    /// the common path used by every embed site that does not need to inspect
    /// the parsed result.
    fn parse_and_push(
        &mut self,
        candidate: &EmbedCandidate,
        doc_file_source: &DocumentFileSource,
        embedded_file_source: Option<JsFileSource>,
        nodes: &mut Vec<(AnyParse, EmbedContent, DocumentFileSource)>,
    ) -> Option<()> {
        let parsed = self.detect_and_parse(candidate, doc_file_source, embedded_file_source)?;
        nodes.push(parsed.node);
        Some(())
    }
}

/// Parse an embedded code fragment using the parser for the matched guest language.
fn parse_matched_embed(
    candidate: &EmbedCandidate,
    embed_match: &EmbedMatch,
    ctx: &mut EmbedParseContext,
    embedded_file_source: Option<JsFileSource>,
) -> Option<ParsedEmbed> {
    let content = candidate.content();

    match embed_match.guest {
        GuestLanguage::JsModule
        | GuestLanguage::JsScript
        | GuestLanguage::Jsx
        | GuestLanguage::Ts
        | GuestLanguage::Tsx => {
            let mut js_source = if let Some(efs) = embedded_file_source {
                efs
            } else {
                match embed_match.guest {
                    GuestLanguage::JsModule => JsFileSource::js_module(),
                    GuestLanguage::JsScript => JsFileSource::js_script(),
                    GuestLanguage::Jsx => JsFileSource::jsx(),
                    GuestLanguage::Ts => JsFileSource::ts(),
                    GuestLanguage::Tsx => JsFileSource::tsx(),
                    _ => unreachable!(),
                }
            };
            // Configure EmbeddingKind based on framework + candidate type
            let is_source_level = match candidate {
                EmbedCandidate::Frontmatter { .. } => {
                    js_source = js_source.with_embedding_kind(JsEmbeddingKind::Astro {
                        frontmatter: true,
                        is_class_attribute: false,
                    });
                    true
                }
                EmbedCandidate::Element { .. } => {
                    if ctx.host_file_source.is_svelte() {
                        js_source = js_source.with_embedding_kind(JsEmbeddingKind::Svelte {
                            is_module_script: candidate.has_attribute("module")
                                || candidate.has_attribute_value("context", "module"),
                            is_class_attribute: false,
                            file_kind: SvelteFileKind::Component,
                            embedding_kind: SvelteEmbeddingKind::Source,
                        });
                    } else if ctx.host_file_source.is_vue() {
                        js_source = js_source.with_embedding_kind(JsEmbeddingKind::Vue {
                            is_class_attribute: false,
                            setup: candidate.has_attribute("setup"),
                            is_source: true,
                            event_handler: false,
                            allow_statements: true,
                            slot_props: false,
                            generics_list: false,
                        });
                    }
                    // Astro <script> tags and plain HTML: no EmbeddingKind
                    true
                }
                EmbedCandidate::TextExpression { block_kind, .. } => {
                    if ctx.host_file_source.is_astro() {
                        js_source = js_source.with_embedding_kind(JsEmbeddingKind::Astro {
                            frontmatter: false,
                            is_class_attribute: false,
                        });
                    } else if ctx.host_file_source.is_svelte() {
                        let embedding_kind = match block_kind {
                            EmbedBlockKind::Svelte(SvelteBlockKind::Snippet) => {
                                SvelteEmbeddingKind::SnippetSignature
                            }
                            EmbedBlockKind::Svelte(SvelteBlockKind::EachBinding) => {
                                SvelteEmbeddingKind::EachBinding
                            }
                            EmbedBlockKind::Svelte(SvelteBlockKind::AwaitBinding) => {
                                SvelteEmbeddingKind::AwaitBinding
                            }
                            EmbedBlockKind::Svelte(SvelteBlockKind::Const) => {
                                SvelteEmbeddingKind::LegacyConst
                            }
                            EmbedBlockKind::Svelte(SvelteBlockKind::Declaration) => {
                                SvelteEmbeddingKind::Declaration
                            }
                            EmbedBlockKind::SvelteTextInterpolation => {
                                SvelteEmbeddingKind::TextInterpolation
                            }
                            _ => SvelteEmbeddingKind::Expression,
                        };
                        js_source = js_source.with_embedding_kind(JsEmbeddingKind::Svelte {
                            is_module_script: false,
                            is_class_attribute: false,
                            file_kind: SvelteFileKind::Component,
                            embedding_kind,
                        });
                    } else if ctx.host_file_source.is_vue() {
                        js_source = js_source.with_embedding_kind(JsEmbeddingKind::Vue {
                            is_class_attribute: false,
                            setup: false,
                            is_source: false,
                            event_handler: false,
                            allow_statements: false,
                            slot_props: false,
                            generics_list: false,
                        });
                    }
                    false
                }
                EmbedCandidate::Directive {
                    is_event_handler,
                    is_class_attribute,
                    is_slot_props,
                    is_generics_list,
                    ..
                } => {
                    match ctx.host_file_source.variant() {
                        HtmlVariant::Standard(_) => {}
                        HtmlVariant::Astro => {
                            js_source = js_source.with_embedding_kind(JsEmbeddingKind::Astro {
                                frontmatter: false,
                                is_class_attribute: *is_class_attribute,
                            });
                        }
                        HtmlVariant::Vue => {
                            js_source = js_source.with_embedding_kind(JsEmbeddingKind::Vue {
                                is_class_attribute: *is_class_attribute,
                                setup: false,
                                is_source: false,
                                event_handler: *is_event_handler,
                                allow_statements: false,
                                slot_props: *is_slot_props,
                                generics_list: *is_generics_list,
                            });
                        }
                        HtmlVariant::Svelte => {
                            let embedding_kind = if *is_generics_list {
                                SvelteEmbeddingKind::Generics
                            } else {
                                SvelteEmbeddingKind::Expression
                            };
                            js_source = js_source.with_embedding_kind(JsEmbeddingKind::Svelte {
                                is_module_script: false,
                                file_kind: SvelteFileKind::Component,
                                is_class_attribute: *is_class_attribute,
                                embedding_kind,
                            });
                        }
                        // TODO: Angular support
                        HtmlVariant::Angular => {}
                    }

                    false
                }
                EmbedCandidate::Attribute { .. } => false,
            };

            let doc_source = DocumentFileSource::Js(js_source);
            let options = ctx
                .settings
                .parse_options::<JsLanguage>(ctx.biome_path, &doc_source);
            let parse = parse_js_with_offset_and_cache(
                content.text.text(),
                content.content_offset,
                js_source,
                options,
                ctx.cache,
            );

            Some(ParsedEmbed {
                node: (parse.into(), content, doc_source),
                // Only source-level embeds contribute to embedded_file_source capture
                js_file_source: if is_source_level {
                    Some(js_source)
                } else {
                    None
                },
            })
        }

        GuestLanguage::Css => {
            let css_source = embedded_css_file_source(ctx.host_file_source, candidate);
            let doc_source = DocumentFileSource::Css(css_source);
            let mut options = ctx
                .settings
                .parse_options::<CssLanguage>(ctx.biome_path, &doc_source);
            if !css_source.as_embedding_kind().is_html_style_attribute() {
                if ctx.host_file_source.is_vue() {
                    options.css_modules = CssModulesKind::Vue;
                } else if !ctx.host_file_source.is_html() {
                    options.css_modules = CssModulesKind::Classic;
                }
            }
            let parse = parse_css_with_offset_and_cache(
                content.text.text(),
                css_source,
                content.content_offset,
                ctx.cache,
                options,
                &[],
            );

            Some(ParsedEmbed {
                node: (parse.into(), content, doc_source),
                js_file_source: None,
            })
        }

        GuestLanguage::Json => {
            let doc_source = DocumentFileSource::Json(JsonFileSource::json());
            let options = ctx
                .settings
                .parse_options::<JsonLanguage>(ctx.biome_path, &doc_source);
            let parse = parse_json_with_offset_and_cache(
                content.text.text(),
                content.content_offset,
                ctx.cache,
                options,
            );

            Some(ParsedEmbed {
                node: (parse.into(), content, doc_source),
                js_file_source: None,
            })
        }
    }
}

#[cfg(test)]
#[path = "parse_embedded_nodes.tests.rs"]
mod tests;
