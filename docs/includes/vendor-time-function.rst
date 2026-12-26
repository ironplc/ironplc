Every call in one scan returns the same value, so a loop that waits for
``TIME()`` to change never ends.

``TIME`` holds signed milliseconds. The uptime passes its largest value after
about 24.8 days and continues from the most negative one. The difference of
two results stays correct for intervals under about 24.8 days, so compare
differences and not the results themselves.
