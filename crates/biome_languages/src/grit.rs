use biome_rowan::FileSourceError;
use camino::Utf8Path;

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug, Clone, Default, Copy, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct GritFileSource {
    variant: GritVariant,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(
    Debug, Clone, Default, Copy, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize,
)]
enum GritVariant {
    #[default]
    Standard,
}

impl GritFileSource {
    pub fn grit() -> Self {
        Self {
            variant: GritVariant::Standard,
        }
    }

    /// Returns a possible file extension for this source without a leading dot.
    ///
    /// ## Warning
    ///
    /// Don't use this function to write files on disk, as it might support "multiple extensions for the same file"
    pub const fn file_extension(&self) -> &'static str {
        "grit"
    }

    /// Try to return the HTML file source corresponding to this file name from well-known files
    pub fn try_from_well_known(_: &Utf8Path) -> Result<Self, FileSourceError> {
        // TODO: to be implemented
        Err(FileSourceError::UnknownFileName)
    }

    pub fn try_from_extension(extension: &str) -> Result<Self, FileSourceError> {
        match extension {
            "grit" => Ok(Self::grit()),
            _ => Err(FileSourceError::UnknownExtension),
        }
    }

    pub fn try_from_language_id(language_id: &str) -> Result<Self, FileSourceError> {
        match language_id {
            "grit" => Ok(Self::grit()),
            _ => Err(FileSourceError::UnknownLanguageId),
        }
    }
}

impl TryFrom<&Utf8Path> for GritFileSource {
    type Error = FileSourceError;

    fn try_from(path: &Utf8Path) -> Result<Self, Self::Error> {
        if let Ok(file_source) = Self::try_from_well_known(path) {
            return Ok(file_source);
        }

        let extension =
            biome_fs::normalized_extension(path).ok_or(FileSourceError::MissingFileExtension)?;
        Self::try_from_extension(&extension)
    }
}
