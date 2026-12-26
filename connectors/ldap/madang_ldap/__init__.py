"""Reads the people of AD or another LDAP directory and sends them to Madang. README.md says how to run it.

Only the standard library of Python 3.9 or later is used.
"""


class Failure(Exception):
    """Something that whoever runs the program has to know. The text is for them."""
