//! The Tailwind CSS v4 design system that the Tailwind rules share: the
//! default configuration generated from Tailwind, the user's stylesheet, and
//! the CSS Tailwind generates for a candidate.

mod arbitrary_value_match;
mod candidate;
mod candidate_properties;
mod canonical_utility;
mod design_system;
mod tailwind_preset_v4;
mod tailwind_preset_v4_types;
mod variants;

pub use candidate::TypeHint;
pub(crate) use candidate::{
    CandidatePlacement, Signature, modifies_color_opacity, redundant_type_hint,
};
pub use candidate_properties::CandidateProperties;
pub(crate) use canonical_utility::canonical_utility;
pub use canonical_utility::{CanonicalContext, UtilityRewriteKind};
pub use design_system::TailwindDesignSystem;
pub use tailwind_preset_v4::THEME_COLOR_VALUES;
pub use tailwind_preset_v4_types::TailwindVersion;
pub(crate) use variants::VariantKey;
