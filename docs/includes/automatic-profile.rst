If neither the command line nor the project's
:doc:`ironplc.toml </reference/compiler/project-configuration>` names a profile,
IronPLC uses the one for the type of project it reads. The page of each
:doc:`source format </reference/compiler/source-formats/index>` says which that
is. For any other source, it uses ``iec61131-3-ed2``, strict IEC 61131-3:2003.
