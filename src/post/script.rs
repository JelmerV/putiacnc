//! Sandboxed Rhai scripts for local post packages.
use super::{template::Handler, PostError, PropDef, PropValue};
use rhai::packages::{
    ArithmeticPackage, BasicIteratorPackage, BasicStringPackage, LogicPackage, Package,
};
use rhai::{
    ASTNode, CallFnOptions, Dynamic, Engine, EvalAltResult, Expr, FnAccess, ImmutableString, Map,
    NativeCallContext, OptimizationLevel, Position, Scope, Stmt, AST,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const SOURCE_BYTES: usize = 64 * 1024;
const OPERATIONS: u64 = 100_000;
pub(super) const STRING_BYTES: usize = 16 * 1024;
const MAP_ENTRIES: usize = 256;
const KEY_BYTES: usize = 128;
const PROGRAM_OPERATIONS: u64 = 20_000_000;
const EVENT_REQUESTS: usize = 64;
const PROGRAM_REQUESTS: usize = 250_000;
const PROGRAM_BYTES: usize = 16 * 1024 * 1024;
const LINE_BYTES: usize = 4096;

/// The validated function declarations of a single package. Compiling never evaluates the AST.
#[derive(Debug, Clone)]
pub(super) struct Script {
    pub file: String,
    ast: AST,
    pub handlers: [Option<usize>; Handler::ALL.len()],
}

impl Script {
    pub fn compile(file: &str, src: &str) -> Result<Self, PostError> {
        let fail = |pos: Position, message| PostError {
            file: file.into(),
            line: pos.line(),
            message,
        };
        if src.len() > SOURCE_BYTES {
            return Err(fail(
                Position::NONE,
                format!("script exceeds {SOURCE_BYTES} bytes"),
            ));
        }
        let mut ast = sandbox()
            .compile(src)
            .map_err(|e| fail(e.position(), e.to_string()))?;
        if let Some(stmt) = ast.statements().first() {
            return Err(fail(
                stmt.position(),
                "post.rhai can only define functions at the top level".into(),
            ));
        }
        // Rhai counts map values towards its data limits. Cap map keys as well, and keep new keys
        // in literals where their size can be checked before execution.
        let mut bad = None;
        ast.walk(&mut |path| {
            bad = match path.last() {
                Some(ASTNode::Expr(Expr::Map(map, _))) => map
                    .0
                    .iter()
                    .find(|(key, _)| key.name.len() > KEY_BYTES)
                    .map(|(key, _)| (key.pos, "map keys must be at most 128 bytes")),
                Some(ASTNode::Stmt(stmt @ Stmt::Assignment(assignment)))
                    if matches!(assignment.1.lhs, Expr::Dot(..) | Expr::Index(..)) =>
                {
                    Some((
                        stmt.position(),
                        "assign to a local variable instead of changing an array or map entry",
                    ))
                }
                _ => None,
            };
            bad.is_none()
        });
        if let Some((pos, message)) = bad {
            return Err(fail(pos, message.into()));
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
            let Some(h) = Handler::ALL
                .into_iter()
                .find(|h| h.key() == f.name.as_str())
            else {
                return Err(fail(pos, format!("unknown post handler {}", f.name)));
            };
            if f.params.len() != 2 || f.access != FnAccess::Public || f.this_type.is_some() {
                return Err(fail(
                    pos,
                    format!("define the handler as fn {}(event, ctx)", f.name),
                ));
            }
            handlers[h.idx()] = Some(pos.line().unwrap_or(1));
        }
        ast.set_source(file);
        Ok(Self {
            file: file.into(),
            ast,
            handlers,
        })
    }

    pub fn runtime(
        &self,
        defs: &[PropDef],
        values: &[PropValue],
        units: &str,
        wcs: &str,
        safe_z: f64,
    ) -> Result<Runtime, PostError> {
        let input_bytes = values
            .iter()
            .map(|v| match v {
                PropValue::Text(s) => s.len(),
                _ => 0,
            })
            .sum::<usize>();
        let fail = |message| PostError {
            file: self.file.clone(),
            line: None,
            message,
        };
        if defs.len() + 4 > MAP_ENTRIES
            || defs.iter().any(|d| d.key.len() > KEY_BYTES)
            || input_bytes + units.len() + wcs.len() > STRING_BYTES
        {
            return Err(fail(
                "post properties exceed the script context data limit".into(),
            ));
        }
        let props: Map = defs
            .iter()
            .zip(values)
            .map(|(def, v)| {
                let value = match v {
                    PropValue::Bool(b) => (*b).into(),
                    PropValue::Int(i) => (*i).into(),
                    PropValue::Number(n) => (*n).into(),
                    PropValue::Text(s) => s.as_str().into(),
                };
                (def.key.as_str().into(), value)
            })
            .collect();
        Runtime::new(map([
            ("props", props.into()),
            ("units", units.into()),
            ("wcs", wcs.into()),
            ("safe_z", safe_z.into()),
        ]))
        .map_err(|e| fail(format!("script context: {e}")))
    }
}

/// Effects a handler requested. Only the renderer can turn these into G-code or notes.
#[derive(Clone, Copy)]
pub(super) enum Effect {
    Block,
    Comment,
    Warning,
}

pub(super) struct Request {
    pub effect: Effect,
    pub text: ImmutableString,
    pub line: Option<usize>,
}

#[derive(Default)]
struct Requests {
    pending: Vec<Request>,
    count: usize,
    bytes: usize,
}

impl Requests {
    fn push(&mut self, request: Request) -> Result<(), &'static str> {
        if self.pending.len() >= EVENT_REQUESTS {
            return Err("script exceeded 64 output requests in one event");
        }
        if self.count >= PROGRAM_REQUESTS || self.bytes + request.text.len() > PROGRAM_BYTES {
            return Err("script exceeded the program output budget");
        }
        check_line(&request.text)?;
        self.count += 1;
        self.bytes += request.text.len();
        self.pending.push(request);
        Ok(())
    }
}

/// A runtime belongs to one render, with fresh budgets and no script globals between handler calls.
pub(super) struct Runtime {
    engine: Engine,
    ctx: Dynamic,
    requests: Arc<Mutex<Requests>>,
}

impl Runtime {
    fn new(ctx: Map) -> Result<Self, Box<EvalAltResult>> {
        let mut engine = sandbox();
        let ctx = Dynamic::from_map(ctx);
        engine.ensure_data_size_within_limits(&ctx)?;

        let operations = AtomicU64::new(0);
        engine.on_progress(move |_| {
            (operations.fetch_add(1, Ordering::Relaxed) >= PROGRAM_OPERATIONS)
                .then(|| "script exceeded the program operation budget".into())
        });

        let requests = Arc::new(Mutex::new(Requests::default()));
        for (name, effect) in [
            ("block", Effect::Block),
            ("comment", Effect::Comment),
            ("warning", Effect::Warning),
        ] {
            let buffer = Arc::clone(&requests);
            engine.register_fn(
                name,
                move |call: NativeCallContext, text: ImmutableString| {
                    let pos = call.call_position();
                    let mut buffer = buffer
                        .lock()
                        .map_err(|_| script_error("post output buffer unavailable".into(), pos))?;
                    buffer
                        .push(Request {
                            effect,
                            text,
                            line: pos.line(),
                        })
                        .map_err(|e| script_error(e.into(), pos))
                },
            );
        }
        engine.register_fn(
            "error",
            |call: NativeCallContext, text: ImmutableString| -> Result<(), Box<EvalAltResult>> {
                let token = check_line(&text).map_or_else(Into::into, |()| text.into());
                Err(script_error(token, call.call_position()))
            },
        );

        Ok(Self {
            engine,
            ctx,
            requests,
        })
    }

    pub fn run(
        &self,
        script: &Script,
        handler: Handler,
        event: Map,
    ) -> Result<Vec<Request>, Box<EvalAltResult>> {
        let event = Dynamic::from_map(event);
        self.engine.ensure_data_size_within_limits(&event)?;
        let _ = self.engine.call_fn_with_options::<Dynamic>(
            CallFnOptions::new().eval_ast(false),
            &mut Scope::new(),
            &script.ast,
            handler.key(),
            (event.into_read_only(), self.ctx.clone().into_read_only()),
        )?;
        let mut requests = self
            .requests
            .lock()
            .map_err(|_| script_error("post output buffer unavailable".into(), Position::NONE))?;
        Ok(std::mem::take(&mut requests.pending))
    }
}

pub(super) fn count_written(written: &mut usize, line: &str) -> Result<(), &'static str> {
    check_line(line)?;
    if *written + line.len() > PROGRAM_BYTES {
        return Err("script exceeded the program output budget after formatting");
    }
    *written += line.len();
    Ok(())
}

fn check_line(line: &str) -> Result<(), &'static str> {
    if line.len() > LINE_BYTES {
        return Err("script output exceeds 4096 bytes on one line");
    }
    if line
        .chars()
        .any(|c| (c.is_control() && c != '\t') || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err("script output must be a single line without control characters");
    }
    Ok(())
}

pub(super) fn error_line(err: &EvalAltResult) -> Option<usize> {
    let line = err.position().line();
    if let EvalAltResult::ErrorInFunctionCall(_, _, inner, _) = err {
        error_line(inner).or(line)
    } else {
        line
    }
}

pub(super) fn error_message(err: &EvalAltResult) -> String {
    match err.unwrap_inner() {
        EvalAltResult::ErrorTerminated(token, _) | EvalAltResult::ErrorRuntime(token, _) => {
            token.to_string()
        }
        _ => err.to_string(),
    }
}

fn script_error(token: Dynamic, pos: Position) -> Box<EvalAltResult> {
    // try/catch is disabled. A runtime error retains its source position through helper calls.
    Box::new(EvalAltResult::ErrorRuntime(token, pos))
}

pub(super) fn map<const N: usize>(entries: [(&str, Dynamic); N]) -> Map {
    entries
        .into_iter()
        .map(|(key, value)| (key.into(), value))
        .collect()
}

pub(super) fn number(value: Option<f64>) -> Dynamic {
    value.map_or(Dynamic::UNIT, Dynamic::from)
}

/// Register only the language packages used by posts. The core/standard packages also provide blocking host calls
/// such as sleep, and the default engine supplies a filesystem module resolver when module support is enabled.
pub(super) fn sandbox() -> Engine {
    static LIBS: OnceLock<[rhai::Shared<rhai::Module>; 4]> = OnceLock::new();
    let mut engine = Engine::new_raw();
    for lib in LIBS.get_or_init(|| {
        [
            ArithmeticPackage::new().as_shared_module(),
            BasicIteratorPackage::new().as_shared_module(),
            BasicStringPackage::new().as_shared_module(),
            LogicPackage::new().as_shared_module(),
        ]
    }) {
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

    fn result(src: &str) -> Result<Dynamic, Box<EvalAltResult>> {
        let engine = sandbox();
        let ast = engine.compile(src)?;
        engine.call_fn_with_options(
            CallFnOptions::new().eval_ast(false),
            &mut Scope::new(),
            &ast,
            "run",
            (),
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
            (
                "\nfn on_open(e, c) { c.props.arcs = true; }",
                "array or map entry",
            ),
        ] {
            let err = Script::compile("machines/shop/post.rhai", src).unwrap_err();
            assert_eq!(err.file, "machines/shop/post.rhai");
            assert_eq!(err.line, Some(2), "{err}");
            assert!(err.message.contains(problem), "{err}");
        }
        let key = "a".repeat(KEY_BYTES + 1);
        let err = Script::compile(
            "post.rhai",
            &format!(r#"fn helper() {{ #{{"{key}": 1}} }}"#),
        )
        .unwrap_err();
        assert!(err.message.contains("map keys"), "{err}");
        assert!(Script::compile("post.rhai", &" ".repeat(SOURCE_BYTES + 1)).is_err());
    }

    #[test]
    fn compiles_without_running_the_handlers_or_helpers() {
        let script = Script::compile(
            "post.rhai",
            "fn helper() { loop {} }\nfn on_open(e, c) { helper(); }",
        )
        .unwrap();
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
            (
                r#"let s = "x"; for n in 0..20 { s += s; }"#,
                "Length of string",
            ),
            (
                "let a = [0]; for n in 0..20 { a = [a, a]; }",
                "Size of array",
            ),
            (
                "let a = #{x: 0}; for n in 0..20 { a = #{x: a, y: a}; }",
                "Size of object map",
            ),
        ] {
            let err = result(&format!("fn run() {{\n{body}\n}}")).unwrap_err();
            assert!(err.to_string().contains(problem), "{err}");
        }
    }

    #[test]
    fn output_budget_survives_between_events_and_covers_expansion() {
        let mut requests = Requests {
            count: PROGRAM_REQUESTS - 1,
            bytes: 0,
            pending: vec![],
        };
        let request = || Request {
            effect: Effect::Block,
            text: "G90".into(),
            line: Some(1),
        };
        requests.push(request()).unwrap();
        requests.pending.clear();
        assert_eq!(
            requests.push(request()),
            Err("script exceeded the program output budget")
        );

        requests.count = 0;
        requests.bytes = PROGRAM_BYTES - 2;
        assert_eq!(
            requests.push(request()),
            Err("script exceeded the program output budget")
        );

        let mut written = PROGRAM_BYTES - 2;
        assert_eq!(
            count_written(&mut written, "G90"),
            Err("script exceeded the program output budget after formatting")
        );
    }
}
