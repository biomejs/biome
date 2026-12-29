use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use boa_engine::module::{ModuleLoader, ModuleRequest, Referrer};
use boa_engine::{JsNativeError, JsResult, JsString, Module, Source};
use camino::{Utf8Path, Utf8PathBuf};
use rustc_hash::FxHashMap;

use crate::JsModuleSources;

pub struct JsModuleLoader {
    sources: Arc<JsModuleSources>,
    builtins: RefCell<FxHashMap<JsString, Module>>,
    modules: RefCell<FxHashMap<Utf8PathBuf, Module>>,
}

impl JsModuleLoader {
    pub fn new(sources: Arc<JsModuleSources>) -> Self {
        Self {
            sources,
            builtins: Default::default(),
            modules: Default::default(),
        }
    }

    pub(crate) fn register_module(&self, specifier: JsString, module: Module) {
        self.builtins.borrow_mut().insert(specifier, module);
    }
}

impl ModuleLoader for JsModuleLoader {
    async fn load_imported_module(
        self: Rc<JsModuleLoader>,
        referrer: Referrer,
        request: ModuleRequest,
        context: &RefCell<&mut boa_engine::Context>,
    ) -> JsResult<Module> {
        let specifier = request.specifier();
        if let Some(module) = self.builtins.borrow().get(specifier) {
            return Ok(module.clone());
        }

        let specifier = specifier.to_std_string_lossy();

        let base_dir = referrer
            .path()
            .and_then(|path| path.parent())
            .and_then(Utf8Path::from_path)
            .map(Utf8Path::to_path_buf)
            .or_else(|| self.sources.working_directory())
            .unwrap_or_default();

        match self.sources.resolve(&specifier, &base_dir) {
            Ok(path) => {
                if let Some(module) = self.modules.borrow().get(&path).cloned() {
                    return Ok(module);
                }

                let source = self.sources.read(&path)?;
                let source = Source::from_bytes(source.as_bytes()).with_path(path.as_std_path());
                let module = Module::parse(source, None, &mut context.borrow_mut());

                // Insert the parsed module into the cache.
                if let Ok(module) = &module {
                    self.modules.borrow_mut().insert(path, module.clone());
                }

                module
            }
            Err(err) => Err(JsNativeError::error().with_message(err.to_string()).into()),
        }
    }
}
