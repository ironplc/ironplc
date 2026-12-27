# A Pointer to a Call's Variable Is Checked When It Is Followed

status: proposed
date: 2026-12-27

## Context and Problem Statement

A function's inputs, outputs and local variables exist only during the call.
So do a method's, and any `VAR_TEMP`. A pointer to one that is followed
after the call reads whatever a later call left there on the bytecode VM,
and freed memory on a backend with a real stack.

P2029 refuses `ADR` of a function's input, and
`--allow-ref-stack-variables`, which the `codesys` and `rusty` dialects
enable, turns that off. Two needs pull apart:

* [#2122](https://github.com/ironplc/ironplc/issues/2122) shows that P2029
  misses a function's local variables, a method's variables and
  `VAR_IN_OUT`, and asks for more to be refused.
* OSCAT takes the address of a function's input and uses it before the
  function returns: 32 of its 132 errors under the `twincat` dialect.
  TcUnit 1.3.1 does the same with a method's input, output, local variable
  and result, and with a property's value. It also leaves some of these
  addresses in the inputs of a library function block after the method
  returns.

CODESYS warns against returning a pointer to a variable of a function or
method, or assigning one to a global variable. Neither vendor says what
`ADR` of a function's input may do.

## Decision Drivers

* **Run a user's existing code unchanged.** OSCAT and TcUnit take these
  addresses.
* **A pointer followed after its call must not read another call's
  variables without a message.**
* **A standard program gets the strict rule** that issue 2122 asks for.

## Considered Options

* **1 — refuse the address**, for every variable that lives only during a
  call.
* **2 — refuse letting it escape**, at compile time: the pointer may be
  held only in a variable that also lives only during the call.
* **3 — check when the pointer is followed**, at run time.
* **4 — allow it unchecked**, which is what the flag does today.

## Decision Outcome

Chosen: **the flag chooses between 1 and 3, and nothing turns the check
off**, decided by the maintainer.

1. **Without `--allow-ref-stack-variables`, `ADR` of a variable that lives
   only during a call is P2029.** That includes the variables issue 2122
   lists: a function's local variables, a method's variables, and a
   `VAR_IN_OUT`.
2. **With the flag, the address may be taken, and following it is
   checked.** A function, method or body whose variables have their address
   taken counts its calls. `ADR` of such a variable puts the count in the
   pointer, and an access traps unless that same call is still running. So
   the pointer works in the function and in everything it calls, and traps
   once the function has returned.
3. **Comparing or copying such a pointer never traps.** Only following it
   does.
4. **The compiler still reports P2029 where one statement shows the
   mistake**: the address stored in the function's result or an output, or
   in a global variable.
5. **`ADR` of a `VAR_IN_OUT` names the caller's variable**, and lasts as
   long as that does.
6. **The `twincat` dialect enables the flag**, as `codesys` and `rusty` do.

[Pointers and the Bytes of a Value](../design/pointer-memory-model.md#a-pointer-to-a-variable-that-lives-only-during-a-call)
holds the design.

### Consequences

* Good, because OSCAT's 32 errors go, and TcUnit's use of these addresses
  compiles, with every access still checked.
* Good, because the gaps issue 2122 lists are closed: by P2029 without the
  flag, and by the check with it.
* Bad, because with the flag a mistake is found when the program runs, not
  when it compiles.
* Bad, because without the flag a function may not take the address of its
  own `VAR_IN_OUT`, which compiles today.
* Neutral, because the count has 16 bits. A pointer kept across exactly
  65,536 calls of its function passes the check again. It then names the
  running call's own variable, so the access is still to a variable that
  exists.
* Neutral, because the lowered program relies on a reference never
  outliving what it names. That becomes: a reference is never followed
  after what it names is gone.

### Confirmation

* Analyzer tests report P2029 for each kind of variable issue 2122 lists
  without the flag, and nothing with it.
* End-to-end programs follow the address of a function's input inside the
  function and inside a function it calls, and trap when they follow it
  after the function has returned.
* An end-to-end program leaves such an address in a function block's
  input, as TcUnit does, and runs without a trap as long as it does not
  follow it.

## Pros and Cons of the Options

### 1 — refuse the address, in every dialect

* Good, because it is simple and nothing can go wrong when the program
  runs.
* Bad, because OSCAT's 32 errors stay and TcUnit does not compile.

### 2 — refuse letting it escape

* Good, because a mistake is found when the program compiles.
* Bad, because the analyzer must follow a pointer through assignments and
  calls, and refuse a program when it cannot tell.
* Bad, because it refuses TcUnit, which stores the address of a method's
  local variable in an input of a library function block.
* Bad, because it is a compile-time rule with nothing behind it, which is
  what ADR-0089 exists to avoid.

### 4 — allow it unchecked

* Good, because nothing changes.
* Bad, because a pointer followed after its call is wrong without any
  message.

## More Information

The check is made beside the one
[ADR-0089](0089-every-access-through-a-reference-is-checked-when-it-runs.md)
requires, and uses the same object table, which says which function such a
variable belongs to.

What the vendors' compilers do with `ADR` of a function's input is not
known. Their pages do not say; compiling a small program with each would.
