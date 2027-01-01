- ``text`` writes text for a person to standard error. This is the default.
- ``sarif`` writes a `SARIF 2.1.0 <https://docs.oasis-open.org/sarif/sarif/v2.1.0/sarif-v2.1.0.html>`_
  log to standard output. SARIF is a standard JSON format that tools such as
  GitHub code scanning read. In the log, ``ruleId`` is the problem code.

When there is nothing to report, neither format writes anything. The format
does not change the exit code. An invalid option is always reported as text
on standard error.
