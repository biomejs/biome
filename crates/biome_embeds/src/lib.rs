pub mod bindings;
pub mod components;
mod data;
mod framework_model;
pub mod references;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod visitor;
pub mod vue_directives;

pub use data::{
    EmbeddedData, FrameworkSemanticModel, VueDirectiveResolution, vue_directive_binding_name,
};
pub use framework_model::{FrameworkKind, FrameworkModel};
pub use visitor::{EmbeddedSnippet, collect_embedded_data};
