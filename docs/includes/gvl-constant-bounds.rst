A constant that a TwinCAT global variable list (GVL) declares is named through
the GVL: ``GVL.cLimit`` is the constant ``cLimit`` of the GVL ``GVL``. Inside a
POU that declares a variable with the GVL's name, the variable hides the GVL.
Unless the GVL has ``{attribute 'qualified_only'}``, ``cLimit`` alone names the
constant too. See :doc:`/reference/compiler/source-formats/twincat`.
