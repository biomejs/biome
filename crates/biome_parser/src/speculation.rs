//! Speculative parsing: parsing input as one syntax and undoing the attempt when it turns out
//! to be another, such as `(a, b)` before it is known whether `=>` follows.
//!
//! An attempt runs inside [SpeculativeParser::try_parse], which marks the parser as speculating
//! for its duration. While speculating, error recovery doesn't skip tokens: skipping past the
//! invalid tokens would make a wrong guess look like a successful parse.

use crate::Parser;
use crate::token_source::TokenSource;

/// A [Parser] that can save its position and return to it.
pub trait SpeculativeParser: Parser {
    /// The parser's position and the state needed to return to it.
    type Checkpoint;

    /// Returns a checkpoint for the current position.
    fn checkpoint(&self) -> Self::Checkpoint;

    /// Returns the parser to `checkpoint`, dropping the events, diagnostics, and trivia
    /// recorded after it.
    fn rewind(&mut self, checkpoint: Self::Checkpoint);

    /// Runs `func` as a speculative attempt: keeps everything it parsed when it returns `Ok`,
    /// and rewinds to where the attempt started when it returns `Err`.
    ///
    /// Language-specific parser state changed by `func` survives the rewind. Inside an attempt,
    /// change only state that stays correct after a rollback, such as a record that the attempt
    /// failed at this position.
    fn try_parse<T, E>(&mut self, func: impl FnOnce(&mut Self) -> Result<T, E>) -> Result<T, E> {
        let checkpoint = self.checkpoint();
        self.source_mut().begin_speculation();

        let was_speculating = std::mem::replace(&mut self.context_mut().speculating, true);
        let result = func(self);
        self.context_mut().speculating = was_speculating;

        if result.is_err() {
            self.rewind(checkpoint);
        }

        self.source_mut().end_speculation();
        result
    }
}
