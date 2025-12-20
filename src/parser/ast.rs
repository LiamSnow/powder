use bumpalo::collections::Vec;

use crate::{lexer::tokens::Literal, parser::fstring::FStringFormat};

#[derive(Clone, Debug, PartialEq)]
pub enum Statement<'a> {
    Use {
        path: NamespacePath<'a>,
        r#as: Option<&'a str>,
    },
    Module {
        name: &'a str,
        body: Vec<'a, Statement<'a>>,
    },

    Const {
        name: &'a str,
        r#type: Type<'a>,
        value: Expr<'a>,
    },
    Let {
        name: &'a str,
        r#type: Option<Type<'a>>,
        value: Expr<'a>,
    },
    Assign {
        var: VarAccess<'a>,
        value: Expr<'a>,
    },
    CompoundAssign {
        var: VarAccess<'a>,
        op: Opcode,
        value: Expr<'a>,
    },

    FnDefn {
        name: &'a str,
        params: Vec<'a, ParameterDefn<'a>>,
        return_type: Option<Type<'a>>,
        body: Vec<'a, Statement<'a>>,
    },
    StructDefn {
        name: &'a str,
        fields: Vec<'a, FieldDefn<'a>>,
    },
    EnumDefn {
        name: &'a str,
        variants: Vec<'a, &'a str>,
    },
    TypeDefn {
        name: &'a str,
        value: Type<'a>,
    },

    DashboardDefn {
        name: &'a str,
        body: Vec<'a, Statement<'a>>,
    },
    ElementDefn {
        name: &'a str,
        params: Vec<'a, ParameterDefn<'a>>,
        body: Vec<'a, Statement<'a>>,
    },

    /// bare function call, not assigned to anything
    /// ex. `print("Hello World")`
    FnCall {
        name: VarAccess<'a>,
        params: Vec<'a, Expr<'a>>,
    },
    /// element construction
    ElementInst {
        name: &'a str,
        params: Vec<'a, NamedParameterInst<'a>>,
        body: Vec<'a, Statement<'a>>,
    },

    If {
        cond: Expr<'a>,
        body: Vec<'a, Statement<'a>>,
        r#else: Option<&'a Else<'a>>,
    },
    For {
        var: &'a str,
        iter: Expr<'a>,
        body: Vec<'a, Statement<'a>>,
    },
    While {
        cond: Expr<'a>,
        body: Vec<'a, Statement<'a>>,
    },

    Return(Option<Expr<'a>>),
    Break,
    Continue,

    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Else<'a> {
    If {
        cond: Expr<'a>,
        body: Vec<'a, Statement<'a>>,
        r#else: Option<&'a Else<'a>>,
    },
    Else(Vec<'a, Statement<'a>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParameterDefn<'a> {
    pub name: &'a str,
    pub r#type: Type<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldDefn<'a> {
    pub name: &'a str,
    pub r#type: Type<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NamedParameterInst<'a> {
    pub name: Option<&'a str>,
    pub value: Expr<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldInst<'a> {
    pub name: &'a str,
    // None for shorthand
    pub value: Option<Expr<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Compound<'a> {
    List(Vec<'a, Expr<'a>>),
    Tuple(Vec<'a, Expr<'a>>),
    // Enum is processed as a Var
    Struct {
        name: NamespacePath<'a>,
        fields: Vec<'a, FieldInst<'a>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr<'a> {
    Literal(Literal<'a>),
    Compound(Compound<'a>),

    Var(VarAccess<'a>),
    FnCall {
        name: VarAccess<'a>,
        params: Vec<'a, Expr<'a>>,
    },

    //.
    FString(Vec<'a, FStringPart<'a>>),
    Range {
        min: &'a Expr<'a>,
        max: &'a Expr<'a>,
        inclusive: bool,
    },

    //.
    BinOp(&'a Expr<'a>, Opcode, &'a Expr<'a>),
    LogicalNot(&'a Expr<'a>),
    Neg(&'a Expr<'a>),

    Cast {
        value: &'a Expr<'a>,
        to: Type<'a>,
    },

    Ternary {
        cond: &'a Expr<'a>,
        a: &'a Expr<'a>,
        b: &'a Expr<'a>,
    },

    Query {
        query_type: QueryType,
        /// Can bind component name (for component ObserveValue)
        /// or a subset of observe queries:
        ///  1. DeviceName, DeviceAttached
        ///  2. EntityRegistered
        ///  3. ExtensionAttached
        ///  4. GroupName
        target: Option<&'a str>,
        params: Vec<'a, QueryParam<'a>>,
        r#where: Option<&'a Expr<'a>>,
    },

    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FStringPart<'a> {
    String(&'a str),
    Interp {
        expr: Expr<'a>,
        format: Option<FStringFormat>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct QueryParam<'a> {
    pub name: &'a str,
    pub value: Expr<'a>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Range<'a> {
    pub start: Expr<'a>,
    pub inclusive: bool,
    pub end: Expr<'a>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type<'a> {
    Int,
    Float,
    Bool,
    String,
    List(&'a Type<'a>),
    Query(QueryType),
    Tuple(Vec<'a, Type<'a>>),
    /// struct, enum, or type
    Custom(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryType {
    Bind,
    Observe,
    FilterSet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opcode {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Shl,
    Shr,
    Pow,

    EqEq,
    Neq,
    Lt,
    Le,
    Gt,
    Ge,

    AndAnd,
    OrOr,
    Xor,
    And,
    Or,
}

/// Ex. `my_module::MyEnum`
#[derive(Clone, PartialEq)]
pub struct NamespacePath<'a> {
    pub ns: Vec<'a, &'a str>,
    pub tail: &'a str,
}

/// var         -> "var"
/// cfg.field   -> "cfg"  [Field("cfg")]
/// map["c"]    -> "map"  [Bracket("c")]
/// list[var]   -> "list" [Bracket(var)]
/// list[0]     -> "list" [Bracket(0)]
/// tup.0       -> "tup"  [Tuple(0)]
/// cfg.list[0] -> "cfg"  [Field("list"), Bracket(0)]
#[derive(Clone, PartialEq)]
pub struct VarAccess<'a> {
    pub var: NamespacePath<'a>,
    pub tail: Vec<'a, CompoundPart<'a>>,
}

#[derive(Clone, PartialEq)]
pub enum CompoundPart<'a> {
    // map["key"] or list[0]
    Bracket(Expr<'a>),
    // tup.2
    Tuple(i64),
    // struct.field
    Field(&'a str),
}

impl<'a> std::fmt::Debug for NamespacePath<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for item in &self.ns {
            write!(f, "{item}::")?;
        }
        write!(f, "{}", self.tail)
    }
}

impl<'a> std::fmt::Debug for VarAccess<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.var)?;
        for item in &self.tail {
            write!(f, "{item:?}")?;
        }
        Ok(())
    }
}

impl<'a> std::fmt::Debug for CompoundPart<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use CompoundPart::*;
        match self {
            Bracket(expr) => write!(f, "[{expr:?}]"),
            Tuple(i) => write!(f, ".{i}"),
            Field(name) => write!(f, ".{name}"),
        }
    }
}
