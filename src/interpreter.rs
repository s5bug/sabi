use sabi_parser::ast::{ExprF, Name, Pattern, Sabi, SpannedExpr, StrPart, TopLevel};
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Deref;
use std::rc::Rc;

// TODO these should move to builtins.rs and provide type info there
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Builtin {
    Add,
    Subtract,
    Multiply,
    Divide,

    Equal,
    Greater,
    Lesser,

    Show,
    Print,
}

impl Builtin {
    const ALL: [Builtin; 9] = [
        Builtin::Add,
        Builtin::Subtract,
        Builtin::Multiply,
        Builtin::Divide,
        Builtin::Equal,
        Builtin::Greater,
        Builtin::Lesser,
        Builtin::Show,
        Builtin::Print,
    ];

    pub fn run<'dict, 'src, 'ast>(
        &self,
        args: Vec<Value<'dict, 'src, 'ast>>,
    ) -> Value<'dict, 'src, 'ast> {
        match (self, args.as_slice()) {
            (Builtin::Add, [Value::Int(x), Value::Int(y)]) => Value::Int(x + y),
            (Builtin::Subtract, [Value::Int(x), Value::Int(y)]) => Value::Int(x - y),
            (Builtin::Multiply, [Value::Int(x), Value::Int(y)]) => Value::Int(x * y),
            (Builtin::Divide, [Value::Int(x), Value::Int(y)]) => Value::Int(x / y),
            (Builtin::Equal, [x, y]) => Value::Bool(x == y),
            (Builtin::Greater, [Value::Int(x), Value::Int(y)]) => Value::Bool(x > y),
            (Builtin::Lesser, [Value::Int(x), Value::Int(y)]) => Value::Bool(x < y),
            (Builtin::Show, [v]) => {
                println!("{}", v.show());
                Value::Unit
            }
            (Builtin::Print, [Value::List(l)]) => {
                let to_str: Result<String, ()> = l
                    .iter()
                    .map(|v| match v {
                        Value::Char(c) => Ok(*c),
                        _ => Err(()),
                    })
                    .collect();
                if let Ok(to_str) = to_str {
                    println!("{}", to_str);
                    Value::Unit
                } else {
                    todo!("type error")
                }
            }

            _ => todo!("runtime errors"),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Builtin::Add => "足す",
            Builtin::Subtract => "引く",
            Builtin::Multiply => "掛ける",
            Builtin::Divide => "割る",
            Builtin::Equal => "等しい",
            Builtin::Greater => "多い",
            Builtin::Lesser => "少ない",
            Builtin::Show => "表示",
            Builtin::Print => "出力",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value<'dict, 'src, 'ast> {
    Bool(bool),

    Int(i64),

    Char(char),

    // TODO figure out if this can be Cow or Arc or something
    List(imbl::Vector<Value<'dict, 'src, 'ast>>),

    Unit,

    Closure {
        env: Env<'dict, 'src, 'ast>,
        params: &'ast Vec<Pattern<'src>>,
        body: &'ast SpannedExpr<'dict, 'src>,
    },

    Builtin(Builtin),
}

impl<'dict, 'src, 'ast> Value<'dict, 'src, 'ast> {
    pub fn show(&self) -> String {
        match self {
            Value::Bool(x) => {
                if *x {
                    String::from("真")
                } else {
                    String::from("偽")
                }
            }
            Value::Int(i) => sabi_numbers::print::print_integer(*i),
            Value::Char(c) => format!("『{c}』"),
            Value::List(v) => {
                let with_commas = v.iter().map(Value::show).collect::<Vec<_>>().join("、");
                format!("【{}】", with_commas)
            }
            Value::Unit => String::from("無"),
            Value::Closure { .. } => String::from("《閉包》"),
            Value::Builtin(b) => String::from(b.name()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Env<'dict, 'src, 'ast> {
    bindings: imbl::HashMap<&'src str, Rc<OnceCell<Value<'dict, 'src, 'ast>>>>,
}

impl<'dict, 'src, 'ast> Env<'dict, 'src, 'ast> {
    pub fn new() -> Env<'dict, 'src, 'ast> {
        Env {
            bindings: imbl::HashMap::new(),
        }
    }

    fn insert_param(
        &mut self,
        param: &Pattern<'src>,
        arg: Value<'dict, 'src, 'ast>,
    ) -> Result<(), RuntimeError> {
        match param {
            Pattern::Wildcard => Ok(()),
            Pattern::Var(exact) => {
                self.bindings.insert(exact, Rc::new(OnceCell::from(arg)));
                Ok(())
            }
            Pattern::Nil => match arg {
                Value::List(v) if v.is_empty() => Ok(()),
                _ => Err(RuntimeError::PatternMismatch),
            },
            Pattern::Cons(h, t) => {
                let Value::List(mut v) = arg else {
                    return Err(RuntimeError::PatternMismatch);
                };
                let Some(head) = v.pop_front() else {
                    return Err(RuntimeError::PatternMismatch);
                };
                self.insert_param(h.as_ref(), head)?;
                self.insert_param(t.as_ref(), Value::List(v))?;
                Ok(())
            }
        }
    }

    fn insert_lazy_param(&mut self, param: &Pattern<'src>) -> Result<(), RuntimeError> {
        match param {
            Pattern::Wildcard => Ok(()),
            Pattern::Var(exact) => {
                let rc_oncecell = Rc::new(OnceCell::new());
                self.bindings.insert(exact, rc_oncecell);
                Ok(())
            }
            Pattern::Nil => Ok(()),
            Pattern::Cons(h, t) => {
                self.insert_lazy_param(h.as_ref())?;
                self.insert_lazy_param(t.as_ref())?;
                Ok(())
            }
        }
    }

    fn init_lazy_param(
        &self,
        param: &Pattern<'src>,
        arg: Value<'dict, 'src, 'ast>,
    ) -> Result<(), RuntimeError> {
        match param {
            Pattern::Wildcard => Ok(()),
            Pattern::Var(exact) => {
                let cell = self
                    .bindings
                    .get(exact)
                    .ok_or_else(|| RuntimeError::UnboundVariable((*exact).to_owned()))?;
                cell.set(arg).map_err(|_| RuntimeError::DoubleInitialized)?;
                Ok(())
            }
            Pattern::Nil => match arg {
                Value::List(v) if v.is_empty() => Ok(()),
                _ => Err(RuntimeError::PatternMismatch),
            },
            Pattern::Cons(h, t) => {
                let Value::List(mut v) = arg else {
                    return Err(RuntimeError::PatternMismatch);
                };
                let Some(head) = v.pop_front() else {
                    return Err(RuntimeError::PatternMismatch);
                };
                self.init_lazy_param(h.as_ref(), head)?;
                self.init_lazy_param(t.as_ref(), Value::List(v))?;
                Ok(())
            }
        }
    }

    fn get_value_now(&self, binding: &str) -> Result<Value<'dict, 'src, 'ast>, RuntimeError> {
        let cell = self
            .bindings
            .get(binding)
            .ok_or_else(|| RuntimeError::UnboundVariable(binding.to_owned()))?;
        let value_ref = cell
            .get()
            .ok_or_else(|| RuntimeError::UninitializedVariable(binding.to_owned()))?;
        Ok(value_ref.clone())
    }

    fn get_ambiguous_value_now(
        &self,
        binding: &str,
    ) -> Option<Result<Value<'dict, 'src, 'ast>, RuntimeError>> {
        let cell = self.bindings.get(binding)?;
        let value_ref = cell
            .get()
            .ok_or_else(|| RuntimeError::UninitializedVariable(binding.to_owned()));
        Some(value_ref.cloned())
    }
}

#[derive(Debug)]
pub enum RuntimeError {
    UnboundVariable(String),
    UnboundVariables(Vec<String>),
    AmbiguousVariables(Vec<String>),
    UninitializedVariable(String),
    // TODO what do u even report here
    DoubleInitialized,
    // TODO add error reporting to this
    TypeMismatch,
    // TODO add reporting
    ArityMismatch,
    PatternMismatch,

    NoMain,
}

pub fn run<'ast, 'dict, 'src>(sabi: &'ast Sabi<'dict, 'src>) -> Result<(), RuntimeError> {
    // prefill env with prelude
    let mut env: Env = Env::new();
    for b in Builtin::ALL {
        env.insert_param(&Pattern::Var(b.name()), Value::Builtin(b))?;
    }

    // read stdin entirely to 全入力
    let all_in = std::io::read_to_string(std::io::stdin()).expect("able to eat stdin");
    let all_in_chars = all_in.chars().map(Value::Char).collect();
    env.insert_param(&Pattern::Var("全入力"), Value::List(all_in_chars))?;

    // fill the env with root defns, grab 本
    let mut main: Option<&'ast SpannedExpr<'dict, 'src>> = None;
    for defn in &sabi.defs {
        match defn {
            TopLevel::Def(defn) => {
                env.insert_lazy_param(&Pattern::Var(defn.name))?;
                // TODO error when main is a val and not a def
                if defn.name == "本" {
                    main = Some(&defn.body);
                }
            }
            TopLevel::Val(val) => {
                env.insert_lazy_param(&val.pattern)?;
            }
        }
    }
    for defn in &sabi.defs {
        if let TopLevel::Def(defn) = defn {
            env.init_lazy_param(
                &Pattern::Var(defn.name),
                Value::Closure {
                    env: env.clone(),
                    params: &defn.params,
                    body: &defn.body,
                },
            )?;
        }
    }

    // populate root vals
    for defn in &sabi.defs {
        if let TopLevel::Val(val) = defn {
            let value = interpret(&val.body, &env)?;
            env.init_lazy_param(&val.pattern, value)?;
        }
    }

    // execute 本
    if let Some(main) = main {
        _ = interpret(main, &env)?;

        Ok(())
    } else {
        Err(RuntimeError::NoMain)
    }
}

pub fn interpret<'dict, 'src, 'ast, 'env>(
    mut ex: &'ast SpannedExpr<'dict, 'src>,
    env: &'env Env<'dict, 'src, 'ast>,
) -> Result<Value<'dict, 'src, 'ast>, RuntimeError> {
    let mut env = env.clone();

    loop {
        match &ex.node {
            ExprF::Int(i) => return Ok(Value::Int(*i)),
            ExprF::Nil => return Ok(Value::List(imbl::Vector::new())),
            ExprF::Unit => return Ok(Value::Unit),
            ExprF::Char(c) => return Ok(Value::Char(*c)),
            ExprF::Str(parts) => {
                let mut buf = String::new();
                for part in parts {
                    match part {
                        StrPart::Literal(l) => buf.push_str(&l),
                        StrPart::Interpolation(exp) => {
                            let subvalue = interpret(&exp, &env)?;
                            buf.push_str(&subvalue.show());
                        }
                    }
                }
                let to_imp = buf.chars().map(Value::Char).collect();
                return Ok(Value::List(to_imp));
            }
            ExprF::Var(name) => {
                return match name {
                    Name::Exact(e) => env.get_value_now(e),
                    Name::Candidates(cl) => {
                        let all_candidates_unless_uninit: Result<Vec<_>, _> = cl
                            .iter()
                            .filter_map(|k| env.get_ambiguous_value_now(k))
                            .collect();
                        let all_candidates = all_candidates_unless_uninit?;
                        // TODO Candidates should probably preserve the original name and span for error reporting
                        if all_candidates.len() < 1 {
                            Err(RuntimeError::UnboundVariables(
                                cl.into_iter().copied().map(String::from).collect(),
                            ))
                        } else if all_candidates.len() > 1 {
                            Err(RuntimeError::AmbiguousVariables(
                                cl.into_iter().copied().map(String::from).collect(),
                            ))
                        } else {
                            Ok(all_candidates[0].clone())
                        }
                    }
                };
            }
            ExprF::List(exprs) => {
                let try_interpret_exprs: Result<imbl::Vector<_>, _> =
                    exprs.into_iter().map(|ex| interpret(&ex, &env)).collect();
                return Ok(Value::List(try_interpret_exprs?));
            }
            ExprF::Range {
                lower,
                upper,
                inclusive,
            } => {
                let lower_v = lower
                    .as_deref()
                    .map(|b| interpret(b, &env))
                    .transpose()?
                    .unwrap_or(Value::Int(0));
                let upper_v = interpret(upper.as_ref(), &env)?;
                let range = match (lower_v, upper_v, inclusive) {
                    (Value::Int(l), Value::Int(u), false) => {
                        imbl::Vector::from_iter((l..u).map(Value::Int))
                    }
                    (Value::Int(l), Value::Int(u), true) => {
                        imbl::Vector::from_iter((l..=u).map(Value::Int))
                    }
                    _ => Err(RuntimeError::TypeMismatch)?,
                };
                return Ok(Value::List(range));
            }
            ExprF::Cons(h, t) => {
                let eval_h = interpret(h.as_ref(), &env)?;
                let eval_t = interpret(t.as_ref(), &env)?;
                return if let Value::List(v) = eval_t {
                    let mut result = v.clone();
                    result.push_front(eval_h);
                    Ok(Value::List(result))
                } else {
                    Err(RuntimeError::TypeMismatch)
                };
            }
            ExprF::Lambda { params, body } => {
                let clos = Value::Closure {
                    env: env.clone(),
                    params,
                    body: body.as_ref(),
                };
                return Ok(clos);
            }
            ExprF::Apply { callee, args } => {
                let eval_f = interpret(callee.as_ref(), &env)?;
                let try_eval_args: Result<Vec<Value>, _> =
                    args.into_iter().map(|e| interpret(&e, &env)).collect();
                let eval_args = try_eval_args?;

                match eval_f {
                    Value::Closure {
                        env: mut new_env,
                        params,
                        body,
                    } => {
                        if eval_args.len() != params.len() {
                            Err(RuntimeError::ArityMismatch)?
                        };

                        ex = body;
                        env = new_env.clone();

                        for (param, arg) in params.into_iter().zip(eval_args.into_iter()) {
                            env.insert_param(param, arg)?;
                        }
                    }
                    Value::Builtin(b) => return Ok(b.run(eval_args)),
                    _ => return Err(RuntimeError::TypeMismatch),
                }
            }
            ExprF::Map {
                targets,
                callee,
                extra_args,
            } => {
                todo!()
            }
            ExprF::If {
                condition,
                if_true,
                if_false,
            } => {
                let eval_cond = interpret(condition.as_ref(), &env)?;
                match eval_cond {
                    Value::Bool(x) => {
                        if x {
                            ex = if_true
                        } else {
                            ex = if_false
                        }
                    }
                    _ => return Err(RuntimeError::TypeMismatch),
                }
            }
            ExprF::Let { pattern, rhs, body } => {
                let eval_rhs = interpret(rhs.as_ref(), &env)?;
                let mut new_env = env.clone();
                new_env.insert_param(pattern, eval_rhs)?;
                ex = body;
                env = new_env;
            }
            ExprF::LetRec { bindings, body } => {
                let mut new_env = env.clone();
                for (binding_pat, _) in bindings.iter() {
                    new_env.insert_lazy_param(binding_pat)?;
                }
                for (binding_pat, expr) in bindings.iter() {
                    let bind_val = interpret(expr, &new_env)?;
                    new_env.init_lazy_param(binding_pat, bind_val)?;
                }
                ex = body;
                env = new_env;
            }
            ExprF::Sequence(a, b) => {
                interpret(a.deref(), &env)?;
                ex = b;
            }
        }
    }
}
