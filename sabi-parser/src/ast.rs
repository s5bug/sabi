use chumsky::prelude::SimpleSpan;
use recursion::{Collapsible, MappableFrame, PartiallyApplied};
use std::borrow::Cow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sabi<'dict, 'src> {
    pub defs: Vec<TopLevel<'dict, 'src>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValDef<'dict, 'src> {
    pub span: SimpleSpan,
    pub pattern: Pattern<'src>,
    pub body: SpannedExpr<'dict, 'src>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopLevel<'dict, 'src> {
    Def(Def<'dict, 'src>),
    Val(ValDef<'dict, 'src>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def<'dict, 'src> {
    pub span: SimpleSpan,
    pub name: &'src str,
    pub params: Vec<Pattern<'src>>,
    pub body: SpannedExpr<'dict, 'src>,
}

// pattern allowed on LHS
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern<'src> {
    Wildcard,
    Var(&'src str),
    Nil,
    Cons(Box<Pattern<'src>>, Box<Pattern<'src>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Name<'dict, 'src> {
    // for nouns, katakana, suru verbs
    Exact(&'src str),
    // result of searching jmdict: could be [行き, 行う, 行る] for example
    Candidates(Vec<&'dict str>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrPart<'src, Unboxed> {
    // COW so escapes get handled at parse-time
    Literal(Cow<'src, str>),
    Interpolation(Unboxed),
}

impl<'src, Unboxed> StrPart<'src, Unboxed> {
    pub fn map<B>(self, mut f: impl FnMut(Unboxed) -> B) -> StrPart<'src, B> {
        match self {
            StrPart::Literal(l) => StrPart::Literal(l),
            StrPart::Interpolation(expr) => StrPart::Interpolation(f(expr)),
        }
    }

    pub fn borrow_clone(&self) -> StrPart<'src, &Unboxed> {
        match self {
            StrPart::Literal(l) => StrPart::Literal(l.clone()),
            StrPart::Interpolation(expr) => StrPart::Interpolation(expr),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprF<'dict, 'src, Unboxed, Boxed = Unboxed> {
    Int(i64),
    Nil,
    Unit,

    Char(char),
    Str(Vec<StrPart<'src, Unboxed>>),

    Var(Name<'dict, 'src>),
    List(Vec<Unboxed>),
    Range {
        lower: Option<Boxed>,
        upper: Boxed,
        inclusive: bool,
    },
    Cons(Boxed, Boxed),
    Lambda {
        params: Vec<Pattern<'src>>,
        body: Boxed,
    },
    Apply {
        callee: Boxed,
        args: Vec<Unboxed>,
    },
    Map {
        targets: Vec<Unboxed>,
        callee: Boxed,
        extra_args: Vec<Unboxed>,
    },
    If {
        condition: Boxed,
        if_true: Boxed,
        if_false: Boxed,
    },
    Let {
        pattern: Pattern<'src>,
        rhs: Boxed,
        body: Boxed,
    },
    LetRec {
        bindings: Vec<(Pattern<'src>, Unboxed)>,
        body: Boxed,
    },
    Sequence(Boxed, Boxed),
}

type ExprFExpr<'dict, 'src> =
    ExprF<'dict, 'src, SpannedExpr<'dict, 'src>, Box<SpannedExpr<'dict, 'src>>>;

impl<'dict, 'src, Unboxed> ExprF<'dict, 'src, Unboxed> {
    pub fn map<B>(self, mut f: impl FnMut(Unboxed) -> B) -> ExprF<'dict, 'src, B> {
        match self {
            ExprF::Int(i) => ExprF::Int(i),
            ExprF::Nil => ExprF::Nil,
            ExprF::Unit => ExprF::Unit,
            ExprF::Char(c) => ExprF::Char(c),
            ExprF::Str(parts) => ExprF::Str(parts.into_iter().map(|sp| sp.map(&mut f)).collect()),
            ExprF::Var(v) => ExprF::Var(v),
            ExprF::List(va) => ExprF::List(va.into_iter().map(f).collect()),
            ExprF::Range {
                lower,
                upper,
                inclusive,
            } => ExprF::Range {
                lower: lower.map(&mut f),
                upper: f(upper),
                inclusive,
            },
            ExprF::Cons(h, t) => ExprF::Cons(f(h), f(t)),
            ExprF::Lambda { params, body } => ExprF::Lambda {
                params,
                body: f(body),
            },
            ExprF::Apply { callee, args } => ExprF::Apply {
                callee: f(callee),
                args: args.into_iter().map(f).collect(),
            },
            ExprF::Map {
                targets,
                callee,
                extra_args,
            } => ExprF::Map {
                targets: targets.into_iter().map(&mut f).collect(),
                callee: f(callee),
                extra_args: extra_args.into_iter().map(f).collect(),
            },
            ExprF::If {
                condition,
                if_true,
                if_false,
            } => ExprF::If {
                condition: f(condition),
                if_true: f(if_true),
                if_false: f(if_false),
            },
            ExprF::Let { pattern, rhs, body } => ExprF::Let {
                pattern,
                rhs: f(rhs),
                body: f(body),
            },
            ExprF::LetRec { bindings, body } => ExprF::LetRec {
                bindings: bindings.into_iter().map(|(n, v)| (n, f(v))).collect(),
                body: f(body),
            },
            ExprF::Sequence(a, b) => ExprF::Sequence(f(a), f(b)),
        }
    }
}

impl<'dict, 'src, Unboxed> ExprF<'dict, 'src, Unboxed, Box<Unboxed>> {
    pub fn unbox(self) -> ExprF<'dict, 'src, Unboxed, Unboxed> {
        match self {
            ExprF::Int(i) => ExprF::Int(i),
            ExprF::Nil => ExprF::Nil,
            ExprF::Unit => ExprF::Unit,
            ExprF::Char(c) => ExprF::Char(c),
            ExprF::Str(parts) => ExprF::Str(parts),
            ExprF::Var(v) => ExprF::Var(v),
            ExprF::List(va) => ExprF::List(va),
            ExprF::Range {
                lower,
                upper,
                inclusive,
            } => ExprF::Range {
                lower: lower.map(|l| *l),
                upper: *upper,
                inclusive,
            },
            ExprF::Cons(h, t) => ExprF::Cons(*h, *t),
            ExprF::Lambda { params, body } => ExprF::Lambda {
                params,
                body: *body,
            },
            ExprF::Apply { callee, args } => ExprF::Apply {
                callee: *callee,
                args,
            },
            ExprF::Map {
                targets,
                callee,
                extra_args,
            } => ExprF::Map {
                targets,
                callee: *callee,
                extra_args,
            },
            ExprF::If {
                condition,
                if_true,
                if_false,
            } => ExprF::If {
                condition: *condition,
                if_true: *if_true,
                if_false: *if_false,
            },
            ExprF::Let { pattern, rhs, body } => ExprF::Let {
                pattern,
                rhs: *rhs,
                body: *body,
            },
            ExprF::LetRec { bindings, body } => ExprF::LetRec {
                bindings,
                body: *body,
            },
            ExprF::Sequence(a, b) => ExprF::Sequence(*a, *b),
        }
    }

    pub fn borrow_clone(&self) -> ExprF<'dict, 'src, &Unboxed> {
        match self {
            ExprF::Int(i) => ExprF::Int(*i),
            ExprF::Nil => ExprF::Nil,
            ExprF::Unit => ExprF::Unit,
            ExprF::Char(c) => ExprF::Char(*c),
            ExprF::Str(parts) => ExprF::Str(parts.iter().map(|p| p.borrow_clone()).collect()),
            ExprF::Var(v) => ExprF::Var(v.clone()),
            ExprF::List(va) => ExprF::List(va.iter().collect()),
            ExprF::Range {
                lower,
                upper,
                inclusive,
            } => ExprF::Range {
                lower: lower.as_deref(),
                upper: upper.as_ref(),
                inclusive: *inclusive,
            },
            ExprF::Cons(h, t) => ExprF::Cons(h.as_ref(), t.as_ref()),
            ExprF::Lambda { params, body } => ExprF::Lambda {
                params: params.clone(),
                body: body.as_ref(),
            },
            ExprF::Apply { callee, args } => ExprF::Apply {
                callee: callee.as_ref(),
                args: args.iter().collect(),
            },
            ExprF::Map {
                targets,
                callee,
                extra_args,
            } => ExprF::Map {
                targets: targets.iter().collect(),
                callee: callee.as_ref(),
                extra_args: extra_args.iter().collect(),
            },
            ExprF::If {
                condition,
                if_true,
                if_false,
            } => ExprF::If {
                condition: condition.as_ref(),
                if_true: if_true.as_ref(),
                if_false: if_false.as_ref(),
            },
            ExprF::Let { pattern, rhs, body } => ExprF::Let {
                pattern: pattern.clone(),
                rhs: rhs.as_ref(),
                body: body.as_ref(),
            },
            ExprF::LetRec { bindings, body } => ExprF::LetRec {
                bindings: bindings.iter().map(|(name, e)| (name.clone(), e)).collect(),
                body: body.as_ref(),
            },
            ExprF::Sequence(a, b) => ExprF::Sequence(a.as_ref(), b.as_ref()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpannedExprF<'dict, 'src, Unboxed> {
    pub span: SimpleSpan,
    pub node: ExprF<'dict, 'src, Unboxed>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpannedExpr<'dict, 'src> {
    pub span: SimpleSpan,
    pub node: ExprFExpr<'dict, 'src>,
}

impl<'dict, 'src> SpannedExpr<'dict, 'src> {
    pub fn new(span: SimpleSpan, node: ExprFExpr<'dict, 'src>) -> Self {
        Self { span, node }
    }

    pub fn boxed(span: SimpleSpan, node: ExprFExpr<'dict, 'src>) -> Box<Self> {
        Box::new(Self { span, node })
    }
}

impl<'dict, 'src> MappableFrame for SpannedExprF<'dict, 'src, PartiallyApplied> {
    type Frame<X> = SpannedExprF<'dict, 'src, X>;

    fn map_frame<A, B>(input: Self::Frame<A>, f: impl FnMut(A) -> B) -> Self::Frame<B> {
        SpannedExprF {
            span: input.span,
            node: input.node.map(f),
        }
    }
}

impl<'dict, 'src> Collapsible for SpannedExpr<'dict, 'src> {
    type FrameToken = SpannedExprF<'dict, 'src, PartiallyApplied>;

    fn into_frame(self) -> <Self::FrameToken as MappableFrame>::Frame<Self> {
        SpannedExprF {
            span: self.span,
            node: self.node.unbox(),
        }
    }
}

impl<'dict, 'src, 'a> Collapsible for &'a SpannedExpr<'dict, 'src> {
    type FrameToken = SpannedExprF<'dict, 'src, PartiallyApplied>;

    fn into_frame(self) -> <Self::FrameToken as MappableFrame>::Frame<Self> {
        SpannedExprF {
            span: self.span,
            node: self.node.borrow_clone(),
        }
    }
}
