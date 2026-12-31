use anyhow::{Context, bail};
use proc_macro2::Literal;
use quote::quote;
use std::collections::BTreeSet;
use std::io::Write;
use std::process::{Command, Stdio};
use xtask_codegen::update;
use xtask_glue::{Mode, Result, project_root};

const SASS_PACKAGE: &str = "sass@2.3.0";
const NPX: &str = if cfg!(windows) { "npx.cmd" } else { "npx" };

const MODULES: &[&str] = &["color", "list", "map", "math", "meta", "selector", "string"];

/// Returns a stylesheet that compiles to one declaration per module, such as
/// `math: abs, acos;`, which lists the functions of the module.
fn stylesheet() -> String {
    let mut uses = String::new();
    let mut declarations = String::new();
    for module in MODULES {
        uses.push_str(&format!("@use \"sass:{module}\";\n"));
        declarations.push_str(&format!(
            "{module}: meta.inspect(map.keys(meta.module-functions(\"{module}\")));\n"
        ));
    }
    format!("{uses}a {{\n{declarations}}}\n")
}

fn compile(stylesheet: &str) -> Result<String> {
    let mut child = Command::new(NPX)
        .args(["--yes", SASS_PACKAGE, "--stdin", "--no-source-map"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("Failed to run npx, which comes with Node.js")?;
    child
        .stdin
        .take()
        .context("Missing the standard input of Sass")?
        .write_all(stylesheet.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        bail!("Sass failed with {}", output.status);
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn module_functions<'a>(css: &'a str, module: &str) -> Result<BTreeSet<&'a str>> {
    let names = css
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix(module)?
                .strip_prefix(": ")?
                .strip_suffix(';')
        })
        .with_context(|| format!("Missing the functions of `sass:{module}`"))?;
    names
        .split(", ")
        .map(|name| {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                bail!("Expected a function name in `sass:{module}`, found `{name}`");
            }
            Ok(name)
        })
        .collect()
}

pub fn generate_sass_functions(mode: Mode) -> Result<()> {
    eprintln!("Reading the built-in modules of {SASS_PACKAGE}");

    let css = compile(&stylesheet())?;
    let mut arms = Vec::new();
    for module in MODULES {
        let url = format!("sass:{module}");
        let functions = module_functions(&css, module)?
            .into_iter()
            .map(Literal::string);
        arms.push(quote! { #url => &[#(#functions),*] });
    }
    let tokens = quote! {
        /// Returns the functions of the built-in Sass module at `url`, or `None` if `url` isn't a
        /// known one: <https://sass-lang.com/documentation/modules/>
        pub fn sass_module_functions(url: &str) -> Option<&'static [&'static str]> {
            let functions: &[_] = match url {
                #(#arms,)*
                _ => return None,
            };
            Some(functions)
        }
    };
    let content = xtask_glue::reformat_with_command(tokens, "just gen-sass-functions")?;
    let output_path = project_root().join("crates/biome_css_syntax/src/keywords/generated_sass.rs");

    update(&output_path, &content, &mode)?;
    Ok(())
}
