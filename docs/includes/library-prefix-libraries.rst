A library is either an activated
:doc:`compatibility library </reference/compatibility-libraries/index>`, named
as its manifest names it (``Tc2_Math``), or a project loaded alongside the one
being compiled, named by its project name. Names compare ignoring case.

A project's ``.plcproj`` may give a library it references a ``<Namespace>``
that differs from the library's name. In that project's files the prefix is
then the namespace, and the library's name is not accepted.
