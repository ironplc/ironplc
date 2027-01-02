.. warning::

   Ignore a library only when your project uses nothing from it. IronPLC
   cannot tell which names the ignored library would have declared. A use of
   one is reported as an undeclared name, with nothing that names the library. If
   IronPLC has its own declaration with the same name, the use resolves to
   that declaration without any problem being reported.
