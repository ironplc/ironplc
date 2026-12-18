# Plan: one bad type declaration does not stop the others (#2708)

## Problem

`xform_resolve_type_decl_environment` folds the whole library and returns at
the first error. Declarations sorted after the failing one are not registered,
so unrelated code is reported (P4012 on a function block invocation). An
unresolved array bound, an unknown field or element type, an unknown base type
and an inverted array range all do this.

P2024 for an unresolved bound of an array declared inside a structure has no
source location.

## Change

- Fold one library element at a time. A failing element reports its diagnostic
  and stays as written; the pass continues.
- Label P2024 at the constant that did not resolve.

Not in scope: a type that failed to resolve stays undeclared, so code that uses
it is still reported.
