If neither the command line nor the project's
:doc:`ironplc.toml </reference/compiler/project-configuration>` names a profile,
IronPLC chooses one: ``twincat`` when it reads a TwinCAT project (a
:file:`.sln` or :file:`.plcproj`), and otherwise ``iec61131-3-ed2``, strict
IEC 61131-3:2003.
