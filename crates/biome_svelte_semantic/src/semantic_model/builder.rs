use super::model::*;
use biome_js_syntax::unescape_js_identifier;
use biome_rowan::{RawSyntaxKind, Text, TextRange, TextSize, TokenText};
use rustc_hash::FxHashMap;

#[derive(Default)]
pub(crate) struct ModelBuilder {
    pub(crate) data: SemanticModelData,
}

pub(crate) struct NewSymbol {
    pub(crate) name: TokenText,
    pub(crate) semantic_name: Text,
    pub(crate) range: TextRange,
    pub(crate) declaration: TextRange,
    pub(crate) snippet: Option<SnippetId>,
    pub(crate) scope: ScopeId,
    pub(crate) kind: SymbolKind,
    pub(crate) declares_value: bool,
    pub(crate) declares_type: bool,
    pub(crate) declares_namespace: bool,
}

impl ModelBuilder {
    pub(crate) fn add_scope(&mut self, kind: ScopeKind, parent: Option<ScopeId>) -> ScopeId {
        self.data.scopes.push(ScopeData {
            kind,
            parent,
            symbols: Vec::new(),
            by_name: FxHashMap::default(),
            open: [OpenReasons::default(); Namespace::COUNT],
        })
    }

    pub(crate) fn open(&mut self, scope: ScopeId, namespace: Namespace, reason: OpenReason) {
        self.data.scopes[scope].open[namespace.index()].insert(reason);
    }

    pub(crate) fn open_all(&mut self, scope: ScopeId, reason: OpenReason) {
        for namespace in Namespace::ALL {
            self.open(scope, namespace, reason);
        }
    }

    pub(crate) fn add_script(&mut self, kind: ScriptKind, range: TextRange, scope: ScopeId) {
        self.data.scripts.push(ScriptData {
            kind,
            range,
            scope,
            snippet: None,
        });
    }

    pub(crate) fn add_snippet(
        &mut self,
        range: TextRange,
        offset: TextSize,
        source: biome_languages::JsFileSource,
        host: SnippetHost,
        scope: Option<ScopeId>,
    ) -> SnippetId {
        let id = self.data.snippets.push(SnippetData {
            range,
            offset,
            source,
            host,
            scope,
        });
        if let SnippetHost::Script(script) = host {
            self.data.scripts[script].snippet = Some(id);
        }
        id
    }

    pub(crate) fn add_symbol(&mut self, symbol: NewSymbol) -> SymbolId {
        let semantic_name: Box<str> = symbol.semantic_name.text().into();
        let id = self.data.symbols.push(SymbolData {
            name: symbol.name,
            semantic_name: symbol.semantic_name,
            range: symbol.range,
            declaration: symbol.declaration,
            snippet: symbol.snippet,
            scope: symbol.scope,
            kind: symbol.kind,
            declares_value: symbol.declares_value,
            declares_type: symbol.declares_type,
            declares_namespace: symbol.declares_namespace,
        });
        let scope = &mut self.data.scopes[symbol.scope];
        scope.symbols.push(id);
        scope.by_name.entry(semantic_name).or_default().push(id);
        let uses = self.data.uses.push(Vec::new());
        debug_assert_eq!(uses, id, "`uses` must have one row per symbol");
        id
    }

    pub(crate) fn add_reference(&mut self, reference: ReferenceData) {
        self.data.references.push(reference);
    }

    pub(crate) fn finish(mut self) -> SvelteSemanticModel {
        let symbols = &self.data.symbols;
        let by_position = |left: &SymbolId, right: &SymbolId| {
            let left = &symbols[*left];
            let right = &symbols[*right];
            left.range
                .start()
                .cmp(&right.range.start())
                .then_with(|| left.range.end().cmp(&right.range.end()))
                .then_with(|| left.semantic_name.text().cmp(right.semantic_name.text()))
        };
        for scope in self.data.scopes.iter_mut() {
            scope.symbols.sort_by(by_position);
            for named in scope.by_name.values_mut() {
                named.sort_by(by_position);
            }
        }
        self.data.references.sort_by(|left, right| {
            left.range
                .start()
                .cmp(&right.range.start())
                .then_with(|| left.range.end().cmp(&right.range.end()))
                .then_with(|| left.name.text().cmp(right.name.text()))
                .then_with(|| (left.site as u8).cmp(&(right.site as u8)))
                .then_with(|| (left.namespace as u8).cmp(&(right.namespace as u8)))
                .then_with(|| (left.access as u8).cmp(&(right.access as u8)))
        });
        for uses in self.data.uses.iter_mut() {
            uses.clear();
        }
        for (id, reference) in self.data.references.iter_enumerated() {
            match reference.resolution {
                Resolution::Symbol(symbol) => self.data.uses[symbol].push(id),
                Resolution::Unknowable => {
                    // Lookups use the decoded name, so `foo` must be
                    // indexed as `foo`.
                    let name = unescape_js_identifier(reference.name.text());
                    let name = name.as_ref();
                    self.data.unknowable_names.insert(name.into());
                    if let Some(store) = name.strip_prefix('$') {
                        self.data.unknowable_names.insert(store.into());
                    }
                }
                Resolution::Global | Resolution::Unresolved => {}
            }
        }
        for (id, snippet) in self.data.snippets.iter_enumerated() {
            self.data
                .snippet_by_offset
                .entry(snippet.offset)
                .or_insert(id);
        }
        for (id, symbol) in self.data.symbols.iter_enumerated() {
            self.data.symbol_by_range.entry(symbol.range).or_insert(id);
        }
        SvelteSemanticModel::new(self.data)
    }
}

pub(crate) fn synthetic_name(text: &str) -> TokenText {
    TokenText::new_raw(RawSyntaxKind(0), text)
}
