use crate::runner::execution::Execution;
use biome_service::workspace::TraverseResult;

pub(crate) trait Collector {
    type Result;

    fn collect(self, result: TraverseResult, execution: &dyn Execution) -> Self::Result;
}

impl Collector for () {
    type Result = ();

    fn collect(self, _: TraverseResult, _: &dyn Execution) {}
}
