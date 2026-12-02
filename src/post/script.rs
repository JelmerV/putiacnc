//! Sandboxed Rhai scripts for local post packages.
use super::{template::Handler, PostError};
use rhai::packages::{ArithmeticPackage, BasicIteratorPackage, BasicStringPackage, LogicPackage, Package};
use rhai::{Engine, FnAccess, OptimizationLevel, Position, AST};
#[cfg(test)]
use rhai::EvalAltResult;
use std::sync::OnceLock;

const SOURCE_BYTES: usize = 64 * 1024;
const OPERATIONS: u64 = 100_000;
pub(super) const STRING_BYTES: usize = 16 * 1024;
pub(super) const MAP_ENTRIES: usize = 256;

/// The validated function declarations of a single package. Compiling never evaluates the AST.
#[derive(Debug, Clone)]
pub(super) struct Script {
    pub file: String,
    pub ast: AST,
    pub handlers: [Option<usize>; Handler::ALL.len()],
}

impl Script {
    pub fn compile(file: &str, src: &str) -> Result<Self, PostError> {
        let fail = |pos: Position, message| PostError { file: file.into(), line: pos.line(), message };
        if src.len() > SOURCE_BYTES {
            return Err(fail(Position::NONE, format!("script exceeds {SOURCE_BYTES} bytes")));
        }
        let mut ast = sandbox().compile(src).map_err(|e| fail(e.position(), e.to_string()))?;
        if let Some(stmt) = ast.statements().first() {
            return Err(fail(stmt.position(), "post.rhai can only define functions at the top level".into()));
        }
        let mut handlers = [None; Handler::ALL.len()];
        for f in ast.iter_fn_def() {
            let pos = f.body.start_position();
            if !f.name.starts_with("on_") {
                if matches!(f.name.as_str(), "block" | "comment" | "warning" | "error") {
                    return Err(fail(pos, format!("{} is a reserved post helper", f.name)));
                }
                continue;
            }
            let Some(h) = Handler::ALL.into_iter().find(|h| h.key() == f.name.as_str()) else {
                return Err(fail(pos, format!("unknown post handler {}", f.name)));
            };
            if f.params.len() != 2 || f.access != FnAccess::Public || f.this_type.is_some() {
                return Err(fail(pos, format!("define the handler as fn {}(event, ctx)", f.name)));
            }
            handlers[h.idx()] = Some(pos.line().unwrap_or(1));
        }
        ast.set_source(file);
        Ok(Self { file: file.into(), ast, handlers })
    }
}

/// Register only the language packages used by posts. The core/standard packages also provide blocking host calls
/// such as sleep, and the default engine supplies a filesystem module resolver when module support is enabled.
pub(super) fn sandbox() -> Engine {
    static LIBS: OnceLock<[rhai::Shared<rhai::Module>; 4]> = OnceLock::new();
    let mut engine = Engine::new_raw();
    for lib in LIBS.get_or_init(|| [
        ArithmeticPackage::new().as_shared_module(),
        BasicIteratorPackage::new().as_shared_module(),
        BasicStringPackage::new().as_shared_module(),
        LogicPackage::new().as_shared_module(),
    ]) {
        engine.register_global_module(lib.clone());
    }
    engine
        .set_optimization_level(OptimizationLevel::None)
        .set_max_operations(OPERATIONS)
        .set_max_call_levels(16)
        .set_max_expr_depths(32, 32)
        .set_max_variables(64)
        .set_max_functions(64)
        .set_max_string_size(STRING_BYTES)
        .set_max_array_size(256)
        .set_max_map_size(MAP_ENTRIES)
        .set_fail_on_invalid_map_property(true);
    for symbol in ["eval", "print", "debug", "try", "catch"] {
        engine.disable_symbol(symbol);
    }
    engine
}

#[cfg(test)]
mod tests {
    use super::*;
    use rhai::{CallFnOptions, Dynamic, Scope};

    fn result(src: &str) -> Result<Dynamic, Box<EvalAltResult>> {
        let engine = sandbox();
        let ast = engine.compile(src)?;
        engine.call_fn_with_options(
            CallFnOptions::new().eval_ast(false), &mut Scope::new(), &ast, "run", (),
        )
    }

    #[test]
    fn rejects_script_initializers_and_bad_handler_signatures() {
        for (src, problem) in [
            ("\nloop {}\nfn on_open(e, c) {}", "top level"),
            ("\nfn on_open(e) {}", "fn on_open(event, ctx)"),
            ("\nprivate fn on_open(e, c) {}", "fn on_open(event, ctx)"),
            ("\nfn on_opne(e, c) {}", "unknown post handler"),
            ("\nfn block(x) {}", "reserved post helper"),
            ("\nfn on_open(e, c) { let = ; }", "Expecting"),
        ] {
            let err = Script::compile("machines/shop/post.rhai", src).unwrap_err();
            assert_eq!(err.file, "machines/shop/post.rhai");
            assert_eq!(err.line, Some(2), "{err}");
            assert!(err.message.contains(problem), "{err}");
        }
        assert!(Script::compile("post.rhai", &" ".repeat(SOURCE_BYTES + 1)).is_err());
    }

    #[test]
    fn compiles_without_running_the_handlers_or_helpers() {
        let script = Script::compile("post.rhai", "fn helper() { loop {} }\nfn on_open(e, c) { helper(); }").unwrap();
        assert_eq!(script.file, "post.rhai");
        assert_eq!(script.ast.source(), Some("post.rhai"));
        assert_eq!(script.handlers[Handler::Open.idx()], Some(2));
        assert_eq!(script.handlers[Handler::Linear.idx()], None);
    }

    #[test]
    fn external_access_and_dynamic_evaluation_are_unavailable() {
        for (call, expected) in [
            (r#"import "/tmp/post.rhai" as other;"#, "import"),
            (r#"read_file("/etc/passwd");"#, "read_file"),
            (r#"http_get("https://example.com");"#, "http_get"),
            (r#"exec("echo hi");"#, "exec"),
            ("sleep(3600);", "sleep"),
            (r#"eval("42");"#, "eval"),
            (r#"print("test");"#, "print"),
        ] {
            let err = result(&format!("fn run() {{ {call} }}")).unwrap_err();
            assert!(err.to_string().contains(expected), "{err}");
        }
    }

    #[test]
    fn limits_execution_recursion_and_data() {
        for (body, problem) in [
            ("loop {}", "Too many operations"),
            ("run();", "Stack overflow"),
            (r#"let s = "x"; for n in 0..20 { s += s; }"#, "Length of string"),
            ("let a = [0]; for n in 0..20 { a = [a, a]; }", "Size of array"),
            ("let a = #{x: 0}; for n in 0..20 { a = #{x: a, y: a}; }", "Size of object map"),
        ] {
            let err = result(&format!("fn run() {{\n{body}\n}}")).unwrap_err();
            assert!(err.to_string().contains(problem), "{err}");
        }
    }
}
