#![deny(clippy::use_self)]

mod format_jsdoc_comment;
mod format_jsdoc_markdown;
mod jsdoc;
mod jsdoc_comment;

pub use format_jsdoc_comment::JsdocCommentDebug;
pub use jsdoc::{Jsdoc, JsdocSubject, JsdocTag, JsdocText, jsdoc_comment_before};
pub use jsdoc_comment::JsdocComment;
