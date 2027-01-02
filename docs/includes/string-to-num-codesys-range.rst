For a literal that does not fit the target type, the vendor's
documentation says the result depends on the processor. IronPLC does not emulate an
undefined result: the failure policy applies and the result is zero. That is
IronPLC's choice, not the vendor's behavior.
