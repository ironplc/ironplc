//! A function block's own `EN` and `ENO` (`specs/design/lowered-program.md`,
//! "A function block's own EN and ENO").
//!
//! A function block may declare an `EN` input, an `ENO` output, or both
//! (IEC 61131-3 Edition 2, 2.5.2.1a). Under the `execution-control`
//! alternative of `--policy-en-eno`, they mean that the body runs only while
//! `EN` is `TRUE` and that `ENO` says whether it ran. Lowering writes that
//! meaning at the start of the block's body:
//!
//! * when `EN` is `FALSE`, set `ENO` to `FALSE` and return;
//! * set `ENO` to `TRUE`, which a statement of the body may change.
//!
//! The statements come before the triggers of the block's edge inputs, which
//! are part of the body `EN` skips. Under `ordinary`, `EN` and `ENO` are
//! fields like any other and lowering writes nothing for them. A block that
//! declares neither gets nothing under either alternative.
//!
//! Not lowered yet: a block that inherits `EN` or `ENO` through `EXTENDS`,
//! whose body would have to run the base's declarations. The analyzer
//! reports a function or a method that declares them.

use ironplc_analyzer::semantic_type::FunctionBlockVarType;
use ironplc_container::policy::EnEno;
use ironplc_dsl::common::{FunctionBlockDeclaration, VariableType};
use ironplc_dsl::core::{Id, Located, SourceSpan};
use ironplc_ir::lowered::{Expr, Stmt};

use crate::variables::BodyFrame;
use crate::{Lowered, Lowering, Unlowered};

/// The name of the enable input.
const EN: &str = "EN";

/// The name of the enable output.
const ENO: &str = "ENO";

/// The name, as `block` declares it, of its variable `name` in `section`.
fn declared<'a>(
    block: &'a FunctionBlockDeclaration,
    section: VariableType,
    name: &str,
) -> Option<&'a Id> {
    let name = Id::from(name);
    block
        .variables
        .iter()
        .filter(|decl| decl.var_type == section)
        .filter_map(|decl| decl.identifier.symbolic_id())
        .find(|id| **id == name)
}

impl Lowering<'_> {
    /// The statements that begin the body of `block`, whose frame is
    /// `frame`, for the `EN` input and the `ENO` output it declares, each
    /// with the span of the declaration it is for. Under `execution-control`:
    /// for `EN`, an `If` on `EN` that, when it is `FALSE`, sets `ENO` to
    /// `FALSE` and returns (REQ-LOW-lowering-234); then, for `ENO`, an
    /// `Assign` of `TRUE` to it (REQ-LOW-lowering-235). Under `ordinary`,
    /// none (REQ-LOW-lowering-236).
    pub(crate) fn enable_statements(
        &mut self,
        frame: &BodyFrame,
        block: &FunctionBlockDeclaration,
    ) -> Vec<(SourceSpan, Lowered<Vec<Stmt>>)> {
        let options = self.analysis.context().compiler_options();
        if options.policy_en_eno == EnEno::Ordinary {
            return Vec::new();
        }
        let en = declared(block, VariableType::Input, EN);
        let eno = declared(block, VariableType::Output, ENO);
        let mut statements = Vec::new();
        if self.inherits_enable(block) {
            statements.push((block.name.span(), Err(Unlowered::NotYet)));
        }
        if let Some(en) = en {
            statements.push((en.span(), self.enable_check(frame, en, eno)));
        }
        if let Some(eno) = eno {
            statements.push((
                eno.span(),
                self.enable_output(frame, eno, true, &eno.span()),
            ));
        }
        statements
    }

    /// The `If` on the enable input `en` of the instance of the body of
    /// `frame` that, when it is `FALSE`, sets the enable output `eno`, if
    /// the block declares one, to `FALSE` and returns.
    fn enable_check(&mut self, frame: &BodyFrame, en: &Id, eno: Option<&Id>) -> Lowered<Vec<Stmt>> {
        let span = en.span();
        let place = self.named_place(frame, en, &span)?;
        let enabled = self.read(place, span.clone())?;
        let mut skip = match eno {
            Some(eno) => self.enable_output(frame, eno, false, &span)?,
            None => Vec::new(),
        };
        skip.push(Stmt::return_(span.clone()));
        Ok(vec![Stmt::if_(enabled, Vec::new(), skip, span)?])
    }

    /// The `Assign` of `value` to the enable output `eno` of the instance of
    /// the body of `frame`.
    fn enable_output(
        &mut self,
        frame: &BodyFrame,
        eno: &Id,
        value: bool,
        span: &SourceSpan,
    ) -> Lowered<Vec<Stmt>> {
        let place = self.named_place(frame, eno, span)?;
        let value = Expr::boolean(value, span.clone());
        Ok(vec![self.program.assign(place, value, span.clone())?])
    }

    /// Whether `block` inherits an `EN` input or an `ENO` output through
    /// `EXTENDS`.
    fn inherits_enable(&self, block: &FunctionBlockDeclaration) -> bool {
        let types = self.analysis.context().types();
        let Some(id) = types.id_of(&block.name) else {
            return false;
        };
        let (en, eno) = (Id::from(EN), Id::from(ENO));
        types
            .inheritance_chain(id)
            .skip(1)
            .filter_map(|base| types.block_fields(base))
            .flatten()
            .any(|field| match field.var_type {
                FunctionBlockVarType::Input => field.name == en,
                FunctionBlockVarType::Output => field.name == eno,
                FunctionBlockVarType::InOut | FunctionBlockVarType::Internal => false,
            })
    }
}
