use crate::{RuleKey, RuleMetadata};
use biome_console::markup;
use biome_diagnostics::{Diagnostic, MessageAndDescription, Result};
use rustc_hash::FxHashMap;
use std::any::{Any, TypeId};

#[derive(Debug, Diagnostic)]
#[diagnostic(category = "internalError/io", tags(INTERNAL))]
pub struct ServicesDiagnostic {
    #[message]
    #[description]
    message: MessageAndDescription,
}

impl ServicesDiagnostic {
    pub fn new(rule_name: &str, missing_services: &'static [&'static str]) -> Self {
        let services = missing_services.join(", ");
        Self {
            message: MessageAndDescription::from(
                markup! {
                    "Missing services ["{services}"] for the rule " {rule_name}
                }
                .to_owned(),
            ),
        }
    }
}

/// Builds the services a rule needs from the [ServiceBag].
///
/// The analyzer reuses the returned value across all matches of that rule
/// in a phase. Keep state specific to a single match in the rule instead.
pub trait FromServices: Sized {
    fn from_services(
        rule_key: &RuleKey,
        rule_metadata: &RuleMetadata,
        services: &ServiceBag,
    ) -> Result<Self, ServicesDiagnostic>;
}

#[derive(Debug, Default)]
pub struct ServiceBag {
    services: FxHashMap<TypeId, Box<dyn Any>>,
}

impl ServiceBag {
    pub fn insert_service<T: 'static>(&mut self, service: T) {
        let id = TypeId::of::<T>();
        self.services.insert(id, Box::new(service));
    }

    pub fn get_service<T: 'static>(&self) -> Option<&T> {
        let id = TypeId::of::<T>();
        let svc = self.services.get(&id)?;
        svc.downcast_ref()
    }
}

impl FromServices for () {
    fn from_services(
        _: &RuleKey,
        _: &RuleMetadata,
        _: &ServiceBag,
    ) -> Result<Self, ServicesDiagnostic> {
        Ok(())
    }
}

/// Trait for providing information about extended configurations.
///
/// This allows analyzers to query configuration information without depending
/// on the full `biome_configuration` crate, breaking circular dependencies.
pub trait ExtendedConfigurationProvider: Send + Sync + std::fmt::Debug {
    /// Returns `true` if any extended configuration has `files.includes`
    /// where the first pattern is the catch-all `**`.
    fn any_extended_starts_with_catch_all(&self) -> bool;
}
