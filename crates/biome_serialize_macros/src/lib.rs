//! Derives format-independent serialization and optional Serde forwarding.

use biome_string_case::{Case, StrLikeExtension};
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use std::collections::HashSet;
use syn::visit::{self, Visit};
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, Ident, Meta, Result, Token, Type,
    parse_macro_input, parse_quote, punctuated::Punctuated,
};

#[proc_macro_derive(Serializable, attributes(serializable, serde))]
pub fn derive(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[derive(Default)]
struct Attrs {
    rename: Option<String>,
    rename_all: Option<Naming>,
    rename_fields: Option<Naming>,
    skip: bool,
    predicate: Option<syn::ExprPath>,
    with: Option<syn::ExprPath>,
    into: Option<Type>,
    tag: Option<String>,
    transparent: bool,
    untagged: bool,
    serde: bool,
}

#[derive(Clone, Copy)]
enum Naming {
    Lower,
    Upper,
    Camel,
    Pascal,
    Snake,
    ScreamingSnake,
    Kebab,
    ScreamingKebab,
}

impl Naming {
    fn from_literal(name: syn::LitStr) -> Result<Self> {
        match name.value().as_str() {
            "lowercase" => Ok(Self::Lower),
            "UPPERCASE" => Ok(Self::Upper),
            "camelCase" => Ok(Self::Camel),
            "PascalCase" => Ok(Self::Pascal),
            "snake_case" => Ok(Self::Snake),
            "SCREAMING_SNAKE_CASE" => Ok(Self::ScreamingSnake),
            "kebab-case" => Ok(Self::Kebab),
            "SCREAMING-KEBAB-CASE" => Ok(Self::ScreamingKebab),
            _ => Err(Error::new_spanned(name, "Unsupported naming convention")),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Location {
    Struct,
    Enum,
    Variant,
    Field,
}

impl Attrs {
    fn parse(attrs: &[Attribute], location: Location) -> Result<Self> {
        let container = matches!(location, Location::Struct | Location::Enum);
        let mut result = Self::default();
        let mut serde_with = None;
        let mut serde_bound = None;
        for kind in ["serde", "serializable"] {
            for attr in attrs.iter().filter(|a| a.path().is_ident(kind)) {
                let args = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
                for arg in args {
                    let literal = || match &arg.require_name_value()?.value {
                        syn::Expr::Lit(syn::ExprLit {
                            lit: syn::Lit::Str(s),
                            ..
                        }) => Ok(s.clone()),
                        _ => Err(Error::new_spanned(&arg, "Expected a string literal")),
                    };
                    let key = arg.path().require_ident()?.to_string();
                    match key.as_str() {
                        "rename" => result.rename = Some(literal()?.value()),
                        "rename_all" if location != Location::Field => {
                            result.rename_all = Some(Naming::from_literal(literal()?)?);
                        }
                        "rename_all_fields" if location == Location::Enum => {
                            result.rename_fields = Some(Naming::from_literal(literal()?)?);
                        }
                        "skip" | "skip_serializing" if !container => {
                            arg.require_path_only()?;
                            result.skip = true;
                        }
                        "skip_serializing_if" if location == Location::Field => {
                            result.predicate = Some(literal()?.parse()?)
                        }
                        "serialize_with"
                            if kind == "serializable" && location == Location::Field =>
                        {
                            result.with = Some(literal()?.parse()?)
                        }
                        "serialize_with" => serde_with = Some(arg),
                        "into" if container => result.into = Some(literal()?.parse()?),
                        "tag" if container => result.tag = Some(literal()?.value()),
                        "transparent" if location == Location::Struct => {
                            arg.require_path_only()?;
                            result.transparent = true;
                        }
                        "untagged" if location == Location::Enum => {
                            arg.require_path_only()?;
                            result.untagged = true;
                        }
                        "serde" if kind == "serializable" && container => {
                            arg.require_path_only()?;
                            result.serde = true;
                        }
                        "bound" if kind == "serde" && container => {
                            if let Meta::List(list) = &arg
                                && let Ok(bounds) = list.parse_args_with(
                                    Punctuated::<syn::MetaNameValue, Token![,]>::parse_terminated,
                                )
                                && bounds
                                    .iter()
                                    .all(|bound| bound.path.is_ident("deserialize"))
                            {
                                continue;
                            }
                            serde_bound = Some(arg);
                        }
                        "default"
                        | "deny_unknown_fields"
                        | "deserialize_with"
                        | "skip_deserializing"
                        | "from"
                        | "try_from"
                        | "alias"
                        | "borrow"
                        | "other"
                            if kind == "serde" => {}
                        _ => {
                            return Err(Error::new_spanned(
                                arg,
                                "Unsupported serialization attribute",
                            ));
                        }
                    }
                }
            }
        }
        if result.serde
            && let Some(bound) = serde_bound
        {
            return Err(Error::new_spanned(
                bound,
                "Custom Serde serialization bounds require a separate Serialize derive",
            ));
        }
        if let Some(attr) = serde_with
            && result.with.is_none()
        {
            return Err(Error::new_spanned(
                attr,
                "Unsupported serialization attribute",
            ));
        }
        Ok(result)
    }

    fn name(&self, ident: &Ident, convention: Option<Naming>, variant: bool) -> String {
        if let Some(name) = &self.rename {
            return name.clone();
        }
        let raw = ident.to_string();
        let name = raw.trim_start_matches("r#");
        let Some(convention) = convention else {
            return Case::Camel.convert(name);
        };
        let pascal = || {
            if variant {
                return name.to_owned();
            }
            let mut upper = true;
            name.chars()
                .filter_map(|c| {
                    if c == '_' {
                        upper = true;
                        None
                    } else if std::mem::take(&mut upper) {
                        Some(c.to_ascii_uppercase())
                    } else {
                        Some(c)
                    }
                })
                .collect()
        };
        let snake = || {
            if !variant {
                return name.to_owned();
            }
            let mut s = String::new();
            for (i, c) in name.chars().enumerate() {
                if i > 0 && c.is_uppercase() {
                    s.push('_');
                }
                s.push(c.to_ascii_lowercase());
            }
            s
        };
        match convention {
            Naming::Lower if variant => name.to_ascii_lowercase_cow().into_owned(),
            Naming::Lower => name.to_owned(),
            Naming::Upper => name.to_ascii_uppercase(),
            Naming::Pascal => pascal(),
            Naming::Camel => {
                let mut s = pascal();
                if let Some(first) = s.get_mut(..1) {
                    first.make_ascii_lowercase();
                }
                s
            }
            Naming::Snake => snake(),
            Naming::ScreamingSnake => snake().to_ascii_uppercase(),
            Naming::Kebab => snake().replace('_', "-"),
            Naming::ScreamingKebab => snake().replace('_', "-").to_ascii_uppercase(),
        }
    }
}

/// Skipped fields and custom serialization functions do not require a bound.
struct UsedTypes {
    params: HashSet<Ident>,
    bounds: Vec<syn::TypePath>,
}

impl<'ast> Visit<'ast> for UsedTypes {
    fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
        if ty.qself.is_some() {
            let start = self.bounds.len();
            visit::visit_type_path(self, ty);
            if self.bounds.len() != start {
                // For <I as Iterator>::Item, the item needs a bound, not I.
                self.bounds.truncate(start);
                self.bounds.push(ty.clone());
            }
        } else if ty
            .path
            .segments
            .first()
            .is_some_and(|first| self.params.contains(&first.ident))
        {
            self.bounds.push(ty.clone());
        } else {
            visit::visit_type_path(self, ty);
        }
    }
}

fn expand(input: DeriveInput) -> Result<Tokens> {
    let name = &input.ident;
    let location = if matches!(input.data, Data::Enum(_)) {
        Location::Enum
    } else {
        Location::Struct
    };
    let attrs = Attrs::parse(&input.attrs, location)?;
    let mut generics = input.generics;
    let mut used = UsedTypes {
        params: generics
            .type_params()
            .map(|param| param.ident.clone())
            .collect(),
        bounds: Vec::new(),
    };
    let body = if let Some(target) = &attrs.into {
        quote! {
            let value: #target = self.clone().into();
            ::biome_serialize::Serializable::serialize(&value, __serializer)
        }
    } else {
        match input.data {
            Data::Union(_) => return Err(Error::new_spanned(name, "Cannot serialize a union")),
            Data::Struct(data) => {
                let (pattern, body) = fields(
                    &data.fields,
                    &mut used,
                    attrs.rename_all,
                    attrs.transparent,
                    attrs
                        .tag
                        .as_deref()
                        .map(|tag| (tag, attrs.name(name, None, true))),
                )?;
                quote! { let Self #pattern = self; #body }
            }
            Data::Enum(data) => {
                if attrs.tag.is_some() && attrs.untagged {
                    return Err(Error::new_spanned(
                        name,
                        "An untagged enum cannot have a tag",
                    ));
                }
                let mut arms = Vec::new();
                for variant in data.variants {
                    let options = Attrs::parse(&variant.attrs, Location::Variant)?;
                    let ident = &variant.ident;
                    if options.skip {
                        arms.push(quote! {
                            Self::#ident { .. } => Err(::biome_serialize::SerializationError::new("Cannot serialize a skipped variant").into())
                        });
                        continue;
                    }
                    let wire = options.name(ident, attrs.rename_all, true);
                    let tag = attrs.tag.as_deref().map(|tag| (tag, wire.clone()));
                    let (pattern, value) = fields(
                        &variant.fields,
                        &mut used,
                        options.rename_all.or(attrs.rename_fields),
                        false,
                        tag,
                    )?;
                    let body = if attrs.untagged || attrs.tag.is_some() {
                        value
                    } else if matches!(variant.fields, Fields::Unit) {
                        quote! { ::biome_serialize::Serializable::serialize(#wire, __serializer) }
                    } else {
                        quote! {
                            ::biome_serialize::Serializer::serialize_map(__serializer, Some(1), |__map| {
                                __map.entry(&#wire, &::biome_serialize::erased_from_fn(|__serializer| { #value }))
                            })
                        }
                    };
                    arms.push(quote! {Self::#ident #pattern => {#body}});
                }
                quote!(match self { #(#arms,)* })
            }
        }
    };
    for ty in used.bounds {
        generics
            .make_where_clause()
            .predicates
            .push(parse_quote!(#ty: ::biome_serialize::Serializable));
    }
    let (params, args, bounds) = generics.split_for_impl();
    // A concrete method keeps the traversal in the defining crate instead of
    // instantiating the whole graph in every consumer of the blanket impl.
    let erased = generics.params.is_empty().then(|| quote! {
        fn serialize_erased(&self, serializer: ::biome_serialize::ErasedSerializer<'_>) -> ::core::result::Result<(), ::biome_serialize::SerializationError> {
            ::biome_serialize::Serializable::serialize(self, serializer)
        }
    });
    let forward = attrs.serde.then(|| quote! {
        impl #params ::serde::Serialize for #name #args #bounds {
            fn serialize<__S: ::serde::Serializer>(&self, serializer: __S) -> ::core::result::Result<__S::Ok, __S::Error> {
                ::biome_serialize::adapters::serde::serialize(self, serializer)
            }
        }
    });
    Ok(quote! {
        impl #params ::biome_serialize::Serializable for #name #args #bounds {
            fn serialize<__S: ::biome_serialize::Serializer>(&self, __serializer: __S) -> ::core::result::Result<__S::Output, __S::Error> {
                #body
            }
            #erased
        }
        #forward
    })
}

fn fields(
    fields: &Fields,
    used: &mut UsedTypes,
    naming: Option<Naming>,
    transparent: bool,
    tag: Option<(&str, String)>,
) -> Result<(Tokens, Tokens)> {
    let mut bindings = Vec::new();
    let mut statements = Vec::new();
    let mut dynamic = false;
    let newtype = matches!(fields, Fields::Unnamed(_)) && fields.len() == 1;
    let mut single = None;
    for (index, field) in fields.iter().enumerate() {
        let attr = Attrs::parse(&field.attrs, Location::Field)?;
        let binding = format_ident!("__field_{index}");
        if let Some(ident) = &field.ident {
            bindings.push(quote!(#ident: #binding));
        } else {
            bindings.push(quote!(#binding));
        }
        if attr.skip {
            continue;
        }
        if attr.with.is_none() {
            used.visit_type(&field.ty);
        }
        if newtype || transparent {
            if attr.predicate.is_some() {
                return Err(Error::new_spanned(
                    field,
                    "Cannot conditionally omit a transparent value",
                ));
            }
            let target = if let Some((tag, name)) = &tag {
                quote!(::biome_serialize::Tagged(__serializer, #tag, #name))
            } else {
                quote!(__serializer)
            };
            if single.is_some() {
                return Err(Error::new_spanned(field, "Expected one transparent field"));
            }
            single = Some(if let Some(func) = attr.with {
                quote!(#func(#binding, #target))
            } else {
                quote!(::biome_serialize::Serializable::serialize(#binding, #target))
            });
            continue;
        }
        let value = if let Some(func) = &attr.with {
            quote!(&::biome_serialize::erased_from_fn(|s| #func(#binding,s)))
        } else {
            quote!(#binding)
        };
        let stmt = if let Some(ident) = &field.ident {
            let key = attr.name(ident, naming, false);
            if tag.as_ref().is_some_and(|(tag, _)| *tag == key) {
                return Err(Error::new_spanned(
                    field,
                    "Field conflicts with the internal tag",
                ));
            }
            quote!(__builder.entry(&#key, #value)?;)
        } else {
            quote!(__builder.element(#value)?;)
        };
        if let Some(predicate) = attr.predicate {
            dynamic = true;
            statements.push(quote!(if !#predicate(#binding) {#stmt}));
        } else {
            statements.push(stmt);
        }
    }
    let pattern = match fields {
        Fields::Named(_) => quote!({#(#bindings),*}),
        Fields::Unnamed(_) => quote!((#(#bindings),*)),
        Fields::Unit => quote!(),
    };
    if let Some(body) = single {
        return Ok((pattern, body));
    }
    if newtype || transparent {
        return Err(Error::new_spanned(
            fields,
            "Expected one serializable field",
        ));
    }
    if let Some((tag, name)) = &tag {
        if matches!(fields, Fields::Unnamed(_)) {
            return Err(Error::new_spanned(fields, "Cannot internally tag a tuple"));
        }
        statements.insert(0, quote!(__builder.entry(&#tag, &#name)?;));
    } else if matches!(fields, Fields::Unit) {
        return Ok((
            pattern,
            quote!(::biome_serialize::Serializable::serialize(
                &(),
                __serializer
            )),
        ));
    }
    let count = statements.len();
    let length = if dynamic {
        quote!(None)
    } else {
        quote!(Some(#count))
    };
    let method = if matches!(fields, Fields::Unnamed(_)) {
        quote!(serialize_array)
    } else {
        quote!(serialize_map)
    };
    Ok((
        pattern,
        quote! {
            ::biome_serialize::Serializer::#method(__serializer, #length, |__builder| {
                #(#statements)*
                Ok(())
            })
        },
    ))
}
